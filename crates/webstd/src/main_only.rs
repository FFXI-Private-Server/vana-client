/// A value only the main thread touches (a browser's GPU objects belong to the thread that made them), inside data
/// other threads build and hand over while it is still empty.
#[derive(Debug, Default)]
pub struct MainOnly<T: Default>(std::mem::ManuallyDrop<T>);

// SAFETY: every use checks for the main thread; elsewhere a drop leaks instead.
unsafe impl<T: Default> Send for MainOnly<T> {}
unsafe impl<T: Default> Sync for MainOnly<T> {}

impl<T: Default> std::ops::Deref for MainOnly<T> {
    type Target = T;
    fn deref(&self) -> &T {
        assert!(crate::on_main(), "a GPU object used off the main thread");
        &self.0
    }
}

impl<T: Default> Drop for MainOnly<T> {
    fn drop(&mut self) {
        if crate::on_main() {
            // SAFETY: dropped once, here.
            unsafe { std::mem::ManuallyDrop::drop(&mut self.0) }
        }
    }
}
