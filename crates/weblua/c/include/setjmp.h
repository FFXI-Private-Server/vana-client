#pragma once
typedef __INTPTR_TYPE__ jmp_buf[8];
int setjmp(jmp_buf) __attribute__((returns_twice)); _Noreturn void longjmp(jmp_buf,int);
