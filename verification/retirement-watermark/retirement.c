#include <stdint.h>
/* Independent scalar reference. Authentication/acknowledgement prevalidated. */
int retire_gate(int compact, int auth, int ack, int live, int existing, int exact,
                int commit, uint64_t high, uint64_t floor, uint64_t epoch) {
    if (!auth || floor > high || (existing && (epoch <= floor || epoch > high))) return 0;
    if (compact) {
        if (!ack) return 0;
        if (epoch == floor) return 2;
        return !live && commit && epoch == high ? 4 : 0;
    }
    if (!epoch) return 0;
    if (epoch <= floor) return 3;
    if (existing) return exact ? 2 : 0;
    return high != UINT64_MAX && epoch == high + 1 && commit ? 1 : 0;
}
