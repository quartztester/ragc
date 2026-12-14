/* MSVC-6 compat shim for stock Pultorak-Simulator-1.16 TUs under modern g++:
   old MSVC pulled std:: names into global scope (unqualified cout/ostream). */
#include <iostream>
using namespace std;
/* glibc headers leak assert() macro into these TUs; stock code always
   intended the CPM::assert(cpType) member function. */
#ifdef assert
#undef assert
#endif
