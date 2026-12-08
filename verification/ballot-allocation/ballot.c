#include <stdint.h>
/* Standalone public scalar reference; zero means no available ballot. */
uint64_t allocate_ballot(uint64_t previous, uint64_t floor, uint32_t id) {
    const uint64_t radix = UINT64_C(65536);
    if (id == 0 || id >= radix) return 0;
    if (previous && (previous < radix || previous % radix != id)) return 0;
    uint64_t bound = previous > floor ? previous : floor;
    uint64_t residue = bound % radix;
    uint64_t delta = (id + radix - residue) % radix;
    if (!delta) delta = radix;
    if (bound < radix && id > bound) delta += radix;
    if (UINT64_MAX - bound < delta) return 0;
    return bound + delta;
}
