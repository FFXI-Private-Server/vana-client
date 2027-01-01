#pragma once
#include <stddef.h>
#include <stdarg.h>
#define BUFSIZ 1024
#define EOF (-1)
typedef struct weblua_file FILE;
#define stdin ((FILE*)0)
#define stdout ((FILE*)1)
#define stderr ((FILE*)2)
int snprintf(char*,size_t,const char*,...); int fprintf(FILE*,const char*,...); int fflush(FILE*); size_t fwrite(const void*,size_t,size_t,FILE*);
FILE *fopen(const char*,const char*); FILE *freopen(const char*,const char*,FILE*); int fclose(FILE*); int getc(FILE*); int ungetc(int,FILE*); size_t fread(void*,size_t,size_t,FILE*); int feof(FILE*); int ferror(FILE*);
int remove(const char*); int rename(const char*,const char*); char *tmpnam(char*); int fputs(const char*,FILE*);
#define L_tmpnam 20
