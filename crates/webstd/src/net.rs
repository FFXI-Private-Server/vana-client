//! Sockets through the site's bridge (web/bridge.py): a WebSocket each, all kept by one worker of the page
//! (web/net.js) that never sleeps, so a thread may wait here for what arrives there. A datagram, or a run of a TCP
//! stream, is a message.

pub use std::net::*;

use crate::sync::{Arc, Condvar, Mutex, OnceLock};
use crate::time::Instant;
use std::collections::{HashMap, VecDeque};
use std::io::{self, Error, ErrorKind, Read, Write};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use wasm_bindgen::prelude::*;

#[derive(Default)]
struct State {
    open: bool,
    /// The far end closed, or the bridge refused.
    closed: bool,
    data: VecDeque<Vec<u8>>,
    /// Bytes of the first of `data` already read (TCP).
    at: usize,
}

struct Socket {
    id: u32,
    peer: SocketAddr,
    state: Mutex<State>,
    change: Condvar,
}

static NEXT: AtomicU32 = AtomicU32::new(1);
static SOCKETS: OnceLock<Mutex<HashMap<u32, std::sync::Weak<Socket>>>> = OnceLock::new();
/// What net.js is to do: (socket, kind, port or bytes). It waits on COUNT.
static QUEUE: Mutex<VecDeque<Order>> = Mutex::new(VecDeque::new());
static COUNT: AtomicU32 = AtomicU32::new(0);
/// The server's address, for any host name: the bridge reaches no other.
static SERVER: OnceLock<Ipv4Addr> = OnceLock::new();

enum Order {
    Open(u32, &'static str, u16),
    Send(u32, Vec<u8>),
    Close(u32),
}

fn sockets() -> &'static Mutex<HashMap<u32, std::sync::Weak<Socket>>> {
    SOCKETS.get_or_init(Default::default)
}

fn order(o: Order) {
    QUEUE.lock().unwrap().push_back(o);
    COUNT.fetch_add(1, Ordering::SeqCst);
    // SAFETY: a wake on a static.
    unsafe { core::arch::wasm32::memory_atomic_notify(COUNT.as_ptr() as *mut i32, 1) };
}

fn find(id: u32) -> Option<Arc<Socket>> {
    sockets().lock().unwrap().get(&id)?.upgrade()
}

/// Sets the server's address (the page, before the client starts).
pub fn set_server(ip: Ipv4Addr) {
    let _ = SERVER.set(ip);
}

/// Where net.js waits for orders: an index into the memory as Int32Array.
#[wasm_bindgen]
pub fn web_net_flag() -> u32 {
    COUNT.as_ptr() as u32 / 4
}

/// The next order: [socket, "tcp" | "udp", port], [socket, bytes], [socket] to close, or undefined.
#[wasm_bindgen]
pub fn web_net_next() -> JsValue {
    let Some(o) = QUEUE.lock().unwrap().pop_front() else { return JsValue::UNDEFINED };
    match o {
        Order::Open(id, kind, port) => js_sys::Array::of3(&id.into(), &kind.into(), &port.into()).into(),
        Order::Send(id, b) => js_sys::Array::of2(&id.into(), &js_sys::Uint8Array::from(b.as_slice())).into(),
        Order::Close(id) => js_sys::Array::of1(&id.into()).into(),
    }
}

/// A socket's news: opened (no bytes), a message, or closed.
#[wasm_bindgen]
pub fn web_net_event(id: u32, bytes: Option<Vec<u8>>, closed: bool) {
    let Some(s) = find(id) else { return };
    let mut st = s.state.lock().unwrap();
    st.closed |= closed;
    match bytes {
        Some(b) => st.data.push_back(b),
        None => st.open |= !closed,
    }
    s.change.notify_all();
}

impl Socket {
    fn open(kind: &'static str, peer: SocketAddr) -> Arc<Self> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let s = Arc::new(Self { id, peer, state: Default::default(), change: Condvar::new() });
        sockets().lock().unwrap().insert(id, Arc::downgrade(&s));
        order(Order::Open(id, kind, peer.port()));
        s
    }

    /// Waits until `f` answers.
    fn wait<R>(&self, limit: Option<Duration>, mut f: impl FnMut(&mut State) -> Option<R>) -> io::Result<R> {
        let end = limit.map(|d| Instant::now() + d);
        let mut st = self.state.lock().unwrap();
        loop {
            if let Some(r) = f(&mut st) {
                return Ok(r);
            }
            st = match end {
                None => self.change.wait(st).unwrap(),
                Some(end) => {
                    let left = end.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(ErrorKind::WouldBlock.into());
                    }
                    self.change.wait_timeout(st, left).unwrap().0
                }
            };
        }
    }

    fn close(&self) {
        let mut st = self.state.lock().unwrap();
        if !std::mem::replace(&mut st.closed, true) {
            order(Order::Close(self.id));
        }
        self.change.notify_all();
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        sockets().lock().unwrap().remove(&self.id);
        if !self.state.get_mut().unwrap().closed {
            order(Order::Close(self.id));
        }
    }
}

/// Reads' time limit, shared by a socket's clones as the system's is; zero: do not wait.
#[derive(Clone, Default)]
struct Limit(Arc<Mutex<Option<Duration>>>);

impl Limit {
    fn get(&self) -> Option<Duration> {
        *self.0.lock().unwrap()
    }
    fn set(&self, d: Option<Duration>) -> io::Result<()> {
        *self.0.lock().unwrap() = d;
        Ok(())
    }
}

#[derive(Clone)]
pub struct TcpStream {
    s: Arc<Socket>,
    limit: Limit,
}

impl std::fmt::Debug for TcpStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TcpStream({})", self.s.peer)
    }
}

impl TcpStream {
    pub fn connect<A: ToSocketAddrs>(a: A) -> io::Result<Self> {
        let a = a.to_socket_addrs()?.next().ok_or(ErrorKind::AddrNotAvailable)?;
        Self::connect_timeout(&a, Duration::from_secs(20))
    }
    pub fn connect_timeout(a: &SocketAddr, d: Duration) -> io::Result<Self> {
        let s = Socket::open("tcp", *a);
        let open = s
            .wait(Some(d), |st| (st.open || st.closed).then_some(!st.closed || !st.data.is_empty()))
            .map_err(|_| ErrorKind::TimedOut)?;
        if open { Ok(Self { s, limit: Default::default() }) } else { Err(ErrorKind::ConnectionRefused.into()) }
    }
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(self.clone())
    }
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.s.peer)
    }
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(SocketAddr::from(([127, 0, 0, 1], 49152)))
    }
    pub fn shutdown(&self, _: Shutdown) -> io::Result<()> {
        self.s.close();
        Ok(())
    }
    pub fn set_read_timeout(&self, d: Option<Duration>) -> io::Result<()> {
        self.limit.set(d)
    }
    pub fn set_write_timeout(&self, _: Option<Duration>) -> io::Result<()> {
        Ok(())
    }
    pub fn set_nodelay(&self, _: bool) -> io::Result<()> {
        Ok(())
    }
    pub fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        self.limit.set(on.then_some(Duration::ZERO))
    }
    fn fill(&self, buf: &mut [u8], keep: bool) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        self.s.wait(self.limit.get(), |st| {
            let Some(b) = st.data.front() else { return st.closed.then_some(0) };
            let n = buf.len().min(b.len() - st.at);
            buf[..n].copy_from_slice(&b[st.at..st.at + n]);
            if !keep {
                st.at += n;
                if st.at == b.len() {
                    st.at = 0;
                    st.data.pop_front();
                }
            }
            Some(n)
        })
    }
    pub fn peek(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.fill(buf, true)
    }
    fn put(&self, b: &[u8]) -> io::Result<usize> {
        if self.s.state.lock().unwrap().closed {
            return Err(ErrorKind::BrokenPipe.into());
        }
        order(Order::Send(self.s.id, b.to_vec()));
        Ok(b.len())
    }
}

impl Read for &TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.fill(buf, false)
    }
}
impl Read for TcpStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.fill(buf, false)
    }
}
impl Write for &TcpStream {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.put(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl Write for TcpStream {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.put(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A UDP socket to one peer (`connect`), all the client's zone session needs.
#[derive(Clone, Default)]
pub struct UdpSocket {
    s: Arc<OnceLock<Arc<Socket>>>,
    limit: Limit,
    port: u16,
}

impl UdpSocket {
    pub fn bind<A: ToSocketAddrs>(a: A) -> io::Result<Self> {
        let port = a.to_socket_addrs()?.next().map_or(0, |a| a.port());
        Ok(Self { port, ..Default::default() })
    }
    pub fn connect<A: ToSocketAddrs>(&self, a: A) -> io::Result<()> {
        let a = a.to_socket_addrs()?.next().ok_or(ErrorKind::AddrNotAvailable)?;
        self.s.set(Socket::open("udp", a)).map_err(|_| Error::from(ErrorKind::Unsupported))
    }
    fn socket(&self) -> io::Result<&Arc<Socket>> {
        self.s.get().ok_or_else(|| ErrorKind::NotConnected.into())
    }
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(self.clone())
    }
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(SocketAddr::from(([0, 0, 0, 0], self.port)))
    }
    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.socket()?.peer)
    }
    pub fn set_read_timeout(&self, d: Option<Duration>) -> io::Result<()> {
        self.limit.set(d)
    }
    pub fn set_nonblocking(&self, on: bool) -> io::Result<()> {
        self.limit.set(on.then_some(Duration::ZERO))
    }
    pub fn set_broadcast(&self, _: bool) -> io::Result<()> {
        Ok(())
    }
    pub fn set_multicast_ttl_v4(&self, _: u32) -> io::Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
    pub fn set_multicast_loop_v4(&self, _: bool) -> io::Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
    /// As a network would, a closed bridge just loses it.
    pub fn send(&self, b: &[u8]) -> io::Result<usize> {
        order(Order::Send(self.socket()?.id, b.to_vec()));
        Ok(b.len())
    }
    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        self.socket()?.wait(self.limit.get(), |st| {
            let b = st.data.pop_front()?;
            let n = buf.len().min(b.len());
            buf[..n].copy_from_slice(&b[..n]);
            Some(n)
        })
    }
    pub fn send_to<A: ToSocketAddrs>(&self, _: &[u8], _: A) -> io::Result<usize> {
        Err(ErrorKind::Unsupported.into())
    }
    pub fn recv_from(&self, _: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        Err(ErrorKind::Unsupported.into())
    }
}

/// std's, but any host name is the server.
pub trait ToSocketAddrs {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>>;
}

fn one(a: SocketAddr) -> io::Result<std::vec::IntoIter<SocketAddr>> {
    Ok(vec![a].into_iter())
}

fn named(host: &str) -> io::Result<IpAddr> {
    match host.parse() {
        Ok(ip) => Ok(ip),
        Err(_) => SERVER.get().map(|&ip| ip.into()).ok_or_else(|| ErrorKind::NotFound.into()),
    }
}

impl ToSocketAddrs for SocketAddr {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        one(*self)
    }
}
impl ToSocketAddrs for SocketAddrV4 {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        one((*self).into())
    }
}
impl ToSocketAddrs for (Ipv4Addr, u16) {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        one((*self).into())
    }
}
impl ToSocketAddrs for (IpAddr, u16) {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        one((*self).into())
    }
}
impl ToSocketAddrs for (&str, u16) {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        one((named(self.0)?, self.1).into())
    }
}
impl ToSocketAddrs for str {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        let (h, p) = self.rsplit_once(':').ok_or(ErrorKind::InvalidInput)?;
        one((named(h)?, p.parse().map_err(|_| ErrorKind::InvalidInput)?).into())
    }
}
impl<T: ToSocketAddrs + ?Sized> ToSocketAddrs for &T {
    fn to_socket_addrs(&self) -> io::Result<std::vec::IntoIter<SocketAddr>> {
        (**self).to_socket_addrs()
    }
}

/// A page cannot listen.
#[derive(Debug)]
pub struct TcpListener(std::convert::Infallible);

impl TcpListener {
    pub fn bind<A: ToSocketAddrs>(_: A) -> io::Result<Self> {
        Err(ErrorKind::Unsupported.into())
    }
    pub fn accept(&self) -> io::Result<(TcpStream, SocketAddr)> {
        match self.0 {}
    }
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        match self.0 {}
    }
    pub fn set_nonblocking(&self, _: bool) -> io::Result<()> {
        match self.0 {}
    }
}
