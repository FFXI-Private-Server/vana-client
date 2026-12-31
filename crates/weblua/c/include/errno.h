#pragma once
extern int weblua_errno;
#define errno weblua_errno
#define ERANGE 34
