#include <stdio.h>
#include <string.h>

struct app {
    const char *abi;
    long (*thunk)(void *code, long *argv);
    void *f1;
    const char *blob;
    int (*dtor)(const char *);
    long *slot;
};
extern const struct app eml_app;
const char eml_abi_0123456789abcdef = 0;

long eml_x_add(long x) { return x + 100; }
long c_two(long a, long b) { return a + 1000; }

int main(void) {
    if (eml_app.abi != &eml_abi_0123456789abcdef) return 2;
    if (strcmp(eml_app.blob, "xyz") != 0) return 3;
    if (eml_app.dtor != puts) return 4;
    eml_app.dtor("dtor ok");
    *eml_app.slot = 5;
    long argv[1] = {1};
    /* f1(1): add -> 101; f2(101): 101 + 5 + 1101 + 1101 + 1 = 2309; g: 4618 */
    long r = eml_app.thunk(eml_app.f1, argv);
    printf("%ld\n", r);
    return r == 4618 ? 0 : 1;
}
