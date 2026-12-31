#pragma once
#include <stddef.h>
#define EXIT_FAILURE 1
#define EXIT_SUCCESS 0
_Noreturn void abort(void); double strtod(const char*,char**); void *realloc(void*,size_t); void free(void*); int abs(int); char *getenv(const char*); _Noreturn void exit(int); int system(const char*);
