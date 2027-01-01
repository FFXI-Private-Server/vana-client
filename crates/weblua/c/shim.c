/* The little of a C library that Lua needs and a browser build has not. */
#include <errno.h>
#include <locale.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

int weblua_errno;

/* ---- setjmp / longjmp, as clang's wasm lowering calls them: a longjmp is a wasm exception. */
struct jump { void *id; uint32_t label; struct { void *env; int val; } arg; };
void __wasm_setjmp(void *env, uint32_t label, void *id) { struct jump *j = env; j->id = id; j->label = label; }
uint32_t __wasm_setjmp_test(void *env, void *id) { struct jump *j = env; return j->label && j->id == id ? j->label : 0; }
void __wasm_longjmp(void *env, int val) {
  struct jump *j = env;
  j->arg.env = env; j->arg.val = val ? val : 1;
  __builtin_wasm_throw(1, &j->arg);
}

/* ---- characters and strings (the C locale) */
int isdigit(int c) { return (unsigned)c - '0' < 10; }
int islower(int c) { return (unsigned)c - 'a' < 26; }
int isupper(int c) { return (unsigned)c - 'A' < 26; }
int isalpha(int c) { return islower(c) || isupper(c); }
int isalnum(int c) { return isalpha(c) || isdigit(c); }
int isspace(int c) { return c == ' ' || (unsigned)c - 9 < 5; }
int iscntrl(int c) { return (unsigned)c < 32 || c == 127; }
int isprint(int c) { return (unsigned)c - 32 < 95; }
int isgraph(int c) { return (unsigned)c - 33 < 94; }
int ispunct(int c) { return isgraph(c) && !isalnum(c); }
int isxdigit(int c) { return isdigit(c) || ((unsigned)c | 32) - 'a' < 6; }
int tolower(int c) { return isupper(c) ? c | 32 : c; }
int toupper(int c) { return islower(c) ? c & 0x5f : c; }
void *memchr(const void *s, int c, size_t n) { for (const unsigned char *p = s; n--; p++) if (*p == (unsigned char)c) return (void *)p; return 0; }
char *strchr(const char *s, int c) { for (;; s++) { if (*s == (char)c) return (char *)s; if (!*s) return 0; } }
int strcmp(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *(unsigned char *)a - *(unsigned char *)b; }
int strncmp(const char *a, const char *b, size_t n) { for (; n && *a && *a == *b; n--) a++, b++; return n ? *(unsigned char *)a - *(unsigned char *)b : 0; }
int strcoll(const char *a, const char *b) { return strcmp(a, b); }
size_t strspn(const char *s, const char *set) { size_t n = 0; while (s[n] && strchr(set, s[n])) n++; return n; }
char *strpbrk(const char *s, const char *set) { for (; *s; s++) if (strchr(set, *s)) return (char *)s; return 0; }
char *strstr(const char *s, const char *t) { size_t n = strlen(t); for (; *s || !n; s++) { if (!strncmp(s, t, n)) return (char *)s; if (!*s) break; } return 0; }
char *strcpy(char *d, const char *s) { memcpy(d, s, strlen(s) + 1); return d; }
char *strerror(int e) { (void)e; return "error"; }
static char point[] = ".";
struct lconv *localeconv(void) { static struct lconv l = { point }; return &l; }
char *setlocale(int c, const char *l) { (void)c; return !l || !*l || !strcmp(l, "C") ? "C" : 0; }

/* ---- printf: Lua's own formats and string.format's. The digits of a double come from Rust. */
int weblua_double(double v, int conv, int prec, int alt, char *out);
struct sink { char *p; size_t n, at; };
static void put(struct sink *s, const char *t, size_t n) { for (; n--; t++, s->at++) if (s->at + 1 < s->n) s->p[s->at] = *t; }
static void pad(struct sink *s, char c, int n) { while (n-- > 0) put(s, &c, 1); }
int snprintf(char *buf, size_t size, const char *f, ...) {
  static char num[512];
  struct sink s = { buf, size, 0 };
  va_list ap; va_start(ap, f);
  for (; *f; f++) {
    if (*f != '%') { put(&s, f, 1); continue; }
    int left = 0, plus = 0, space = 0, alt = 0, zero = 0, width = 0, prec = -1, big = 0;
    for (f++;; f++) { if (*f == '-') left = 1; else if (*f == '+') plus = 1; else if (*f == ' ') space = 1; else if (*f == '#') alt = 1; else if (*f == '0') zero = 1; else break; }
    if (*f == '*') { width = va_arg(ap, int); f++; } else while (isdigit(*f)) width = width * 10 + *f++ - '0';
    if (*f == '.') { f++; prec = 0; if (*f == '*') { prec = va_arg(ap, int); f++; } else while (isdigit(*f)) prec = prec * 10 + *f++ - '0'; }
    for (; *f == 'l' || *f == 'h' || *f == 'z'; f++) big += *f == 'l';
    const char *t = num; int n = 0, neg = 0, number = 1; char pre[3]; int np = 0;
    switch (*f) {
    case 'd': case 'i': case 'u': case 'x': case 'X': case 'o': case 'p': {
      uint64_t v;
      if (*f == 'p') { v = (uintptr_t)va_arg(ap, void *); alt = 1; }
      else if (*f == 'd' || *f == 'i') { int64_t i = big > 1 ? va_arg(ap, long long) : va_arg(ap, int); neg = i < 0; v = neg ? -(uint64_t)i : (uint64_t)i; }
      else v = big > 1 ? va_arg(ap, unsigned long long) : va_arg(ap, unsigned);
      unsigned base = *f == 'x' || *f == 'X' || *f == 'p' ? 16 : *f == 'o' ? 8 : 10;
      const char *digits = *f == 'X' ? "0123456789ABCDEF" : "0123456789abcdef";
      char *e = num + sizeof num, *q = e;
      if (alt && base == 16 && v) { pre[np++] = '0'; pre[np++] = *f == 'X' ? 'X' : 'x'; }
      for (uint64_t x = v; x; x /= base) *--q = digits[x % base];
      if (prec < 0 && q == e) *--q = '0';
      while (e - q < prec && q > num) *--q = '0';
      if (alt && base == 8 && *q != '0') *--q = '0';
      if (prec >= 0) zero = 0;
      t = q; n = e - q; break;
    }
    case 'a': case 'A': case 'e': case 'E': case 'f': case 'F': case 'g': case 'G': {
      double v = va_arg(ap, double);
      neg = __builtin_signbit(v) != 0; if (neg) v = -v;
      n = weblua_double(v, *f, prec, alt, num);
      if (v != v || v == __builtin_inf()) zero = 0;
      break;
    }
    case 'c': num[0] = va_arg(ap, int); n = 1; number = 0; zero = 0; break;
    case 's': t = va_arg(ap, const char *); if (!t) t = "(null)"; if (prec < 0) n = strlen(t); else while (n < prec && t[n]) n++; number = 0; zero = 0; break;
    default: num[0] = *f; n = 1; number = 0; break;
    }
    char sign = !number ? 0 : neg ? '-' : plus ? '+' : space ? ' ' : 0;
    if (*f != 'd' && *f != 'i' && !(((*f | 32) >= 'e' && (*f | 32) <= 'g') || (*f | 32) == 'a')) sign = 0;
    int fill = width - n - np - (sign != 0);
    if (!left && !zero) pad(&s, ' ', fill);
    if (sign) put(&s, &sign, 1);
    put(&s, pre, np);
    if (!left && zero) pad(&s, '0', fill);
    put(&s, t, n);
    if (left) pad(&s, ' ', fill);
  }
  va_end(ap);
  if (size) buf[s.at < size ? s.at : size - 1] = 0;
  return s.at;
}

/* ---- the clock and the calendar; the time zone from the browser */
double weblua_now(void);
int weblua_offset(double unix_s);
time_t time(time_t *t) { time_t n = (time_t)weblua_now(); if (t) *t = n; return n; }
clock_t clock(void) { return (clock_t)((long long)(weblua_now() * 1000) % 2000000000); }
static long long days(long long y, int m, int d) { y -= m <= 2; long long era = (y >= 0 ? y : y - 399) / 400; unsigned yoe = y - era * 400, doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1; return era * 146097 + (long long)(yoe * 365 + yoe / 4 - yoe / 100 + doy) - 719468; }
static struct tm tm;
struct tm *gmtime(const time_t *t) {
  long long z = *t / 86400, r = *t % 86400; if (r < 0) r += 86400, z--;
  tm.tm_hour = r / 3600; tm.tm_min = r / 60 % 60; tm.tm_sec = r % 60; tm.tm_wday = ((z + 4) % 7 + 7) % 7; tm.tm_isdst = 0;
  long long q = z + 719468, era = (q >= 0 ? q : q - 146096) / 146097; unsigned doe = q - era * 146097, yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365, doy = doe - (365 * yoe + yoe / 4 - yoe / 100), mp = (5 * doy + 2) / 153;
  long long y = yoe + era * 400; int m = mp < 10 ? mp + 3 : mp - 9; y += m <= 2;
  tm.tm_mday = doy - (153 * mp + 2) / 5 + 1; tm.tm_mon = m - 1; tm.tm_year = y - 1900; tm.tm_yday = z - days(y, 1, 1);
  return &tm;
}
struct tm *localtime(const time_t *t) { time_t l = *t + weblua_offset((double)*t); return gmtime(&l); }
time_t mktime(struct tm *m) {
  long long mon = m->tm_mon, y = m->tm_year + 1900LL + (mon >= 0 ? mon / 12 : -((11 - mon) / 12)); mon = (mon % 12 + 12) % 12;
  time_t l = (days(y, mon + 1, 1) + m->tm_mday - 1) * 86400 + m->tm_hour * 3600LL + m->tm_min * 60LL + m->tm_sec;
  time_t t = l - weblua_offset((double)l); t = l - weblua_offset((double)t);
  *m = *localtime(&t); return t;
}
static const char *DAY[] = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" }, *MONTH[] = { "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December" };
size_t strftime(char *b, size_t n, const char *f, const struct tm *t) {
  struct sink s = { b, n, 0 }; char x[64];
  for (; *f; f++) {
    if (*f != '%') { put(&s, f, 1); continue; }
    if (*++f == 'E' || *f == 'O') f++;
    int h = t->tm_hour % 12 ? t->tm_hour % 12 : 12, k = -1; const char *w = 0; x[0] = 0;
    switch (*f) {
    case 'a': snprintf(x, 64, "%.3s", DAY[t->tm_wday]); break; case 'A': w = DAY[t->tm_wday]; break;
    case 'b': case 'h': snprintf(x, 64, "%.3s", MONTH[t->tm_mon]); break; case 'B': w = MONTH[t->tm_mon]; break;
    case 'c': strftime(x, 64, "%a %b %e %H:%M:%S %Y", t); break;
    case 'C': k = (t->tm_year + 1900) / 100; break; case 'd': k = t->tm_mday; break; case 'D': case 'x': strftime(x, 64, "%m/%d/%y", t); break;
    case 'e': snprintf(x, 64, "%2d", t->tm_mday); break; case 'F': strftime(x, 64, "%Y-%m-%d", t); break;
    case 'H': k = t->tm_hour; break; case 'I': k = h; break; case 'j': snprintf(x, 64, "%03d", t->tm_yday + 1); break;
    case 'm': k = t->tm_mon + 1; break; case 'M': k = t->tm_min; break; case 'n': w = "\n"; break; case 't': w = "\t"; break;
    case 'p': w = t->tm_hour < 12 ? "AM" : "PM"; break; case 'r': strftime(x, 64, "%I:%M:%S %p", t); break; case 'R': strftime(x, 64, "%H:%M", t); break;
    case 'S': k = t->tm_sec; break; case 'T': case 'X': strftime(x, 64, "%H:%M:%S", t); break;
    case 'u': snprintf(x, 64, "%d", t->tm_wday ? t->tm_wday : 7); break; case 'w': snprintf(x, 64, "%d", t->tm_wday); break;
    case 'U': k = (t->tm_yday + 7 - t->tm_wday) / 7; break; case 'W': k = (t->tm_yday + 7 - (t->tm_wday + 6) % 7) / 7; break;
    case 'y': k = (t->tm_year + 1900) % 100; break; case 'G': case 'Y': snprintf(x, 64, "%d", t->tm_year + 1900); break; case '%': w = "%"; break;
    default: break;
    }
    if (k >= 0) snprintf(x, 64, "%02d", k);
    if (!w) w = x;
    put(&s, w, strlen(w));
  }
  if (s.at >= n) return 0;
  b[s.at] = 0; return s.at;
}

/* ---- no files, no processes */
int fprintf(FILE *f, const char *t, ...) { (void)f; (void)t; return 0; }
int fflush(FILE *f) { (void)f; return 0; }
size_t fwrite(const void *p, size_t s, size_t n, FILE *f) { (void)p; (void)s; (void)f; return n; }
int fputs(const char *s, FILE *f) { (void)s; (void)f; return 0; }
FILE *fopen(const char *p, const char *m) { (void)p; (void)m; return 0; }
FILE *freopen(const char *p, const char *m, FILE *f) { (void)p; (void)m; (void)f; return 0; }
int fclose(FILE *f) { (void)f; return 0; }
int getc(FILE *f) { (void)f; return EOF; }
int ungetc(int c, FILE *f) { (void)c; (void)f; return EOF; }
size_t fread(void *p, size_t s, size_t n, FILE *f) { (void)p; (void)s; (void)n; (void)f; return 0; }
int feof(FILE *f) { (void)f; return 1; }
int ferror(FILE *f) { (void)f; return 1; }
int remove(const char *p) { (void)p; return -1; }
int rename(const char *a, const char *b) { (void)a; (void)b; return -1; }
char *tmpnam(char *b) { (void)b; return 0; }
char *getenv(const char *n) { (void)n; return 0; }
int system(const char *c) { (void)c; return 0; }
void exit(int c) { (void)c; __builtin_trap(); }
void abort(void) { __builtin_trap(); }
/* luaL_newstate's allocator only; mlua brings its own. */
void *realloc(void *p, size_t n) { (void)p; (void)n; return 0; }
void free(void *p) { (void)p; }
