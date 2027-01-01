// 3D explicit material point method (MLS-MPM / APIC, quadratic B-splines on a graded, sparse grid).
// Units: mm, microsecond, mg -> GPa, J, km/s, g/cm3.  The bullet flies along +z.
// Every body has its own velocity field; fields meet only through frictional contact.
//
// Storage: particles are plain float columns kept sorted by grid cell. The grid is a pool of 4x4x4 blocks and only blocks
// that hold material have one; slot[] maps a block position to its place in the pool, 0 = no block.
#include <cub/cub.cuh>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

enum Col { X, Y, Z, J, VX, VY, VZ, VOL, C0, C1, C2, C3, C4, C5, C6, C7, C8, B0, B1, B2, B3, B4, B5, A10, A11, A12, A20, A21, A22,
           EP, RATE, T_, D_, AUX, W_, OP, FE0, FE1, PR, S0, S1, S2, S3, S4, S5, WMAX, INFO, PID, NCOL };
// INFO bits: 0-7 material, 8-15 velocity field, 16 out of play, 17 waiting to be fired, 18 failed
#define DEAD (1u << 16)
#define WAIT (1u << 17)
#define FAIL (1u << 18)
#define IDLE (DEAD | WAIT)

struct Mat { int kind; float rho, G, K, s, gamma, A, B, n, C, m, Tm, cp, D1, D2, D3, D4, D5, spall, Ef, ef, zt, xc, K2, K3, jM, jN, jT, hel, phel, plateau, lock, Ks, xt, ti, gic, efn, asb; };

__constant__ Mat MT[64];
struct Grid {
    int nx, ny, nz, bx, by, bz, nf, nb3;
    float dx, inv; int sx, sy; float mu; int clamp; float cz1, damp; int hf, ng; float dt[16];     // dt: each field has a time step of its own, a power of two times the shortest
         // hf: velocity field of the head behind the armour, 0 = none
    float *kx, *ky, *kz, *px, *py, *pz, *wx, *wy, *wz;
    int *lx, *ly, *lz, *mask, *slot;
    int at[16];     // where the current velocities of each field start: there are two grids, used in turn
    float unit[16], stiff[16];    // full scale of the numbers added up on the grid: the heaviest and the stiffest material of each field
    int grp[16]; float rho[16], bulk[16], fill[16];     // density and stiffness of a field of one material, else 0     // fill: share of a cell two fields must fill before they touch
};
struct Part { float* c[NCOL]; };

#define F(k) (p.c[k][i])
#define INF(i) (((unsigned*)p.c[INFO])[i])
#define DEV __device__ __forceinline__
#define IDF const int i = off + blockIdx.x * blockDim.x + threadIdx.x; if (i >= n) return      // from off up to n
#define ID const int i = blockIdx.x * blockDim.x + threadIdx.x; if (i >= n) return

DEV float3 operator+(float3 a, float3 b) { return make_float3(a.x + b.x, a.y + b.y, a.z + b.z); }
DEV float3 operator-(float3 a, float3 b) { return make_float3(a.x - b.x, a.y - b.y, a.z - b.z); }
DEV float3 operator*(float s, float3 a) { return make_float3(a.x * s, a.y * s, a.z * s); }
DEV float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
DEV float len(float3 a) { return sqrtf(dot(a, a)); }
DEV float3 norm(float3 a) { float l = len(a); return l > 0 ? (1 / l) * a : make_float3(0, 0, 0); }
DEV float3 cross(float3 a, float3 b) { return make_float3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
DEV float clampf(float x, float a, float b) { return fminf(fmaxf(x, a), b); }

struct Sym { float a[6]; };                      // xx yy zz xy xz yz
DEV Sym operator+(Sym x, Sym y) { for (int k = 0; k < 6; k++) x.a[k] += y.a[k]; return x; }
DEV Sym operator*(float s, Sym x) { for (int k = 0; k < 6; k++) x.a[k] *= s; return x; }
DEV float tr(const Sym& s) { return s.a[0] + s.a[1] + s.a[2]; }
DEV Sym diag(float d) { return Sym{{d, d, d, 0, 0, 0}}; }
DEV Sym devi(Sym s) { float t = tr(s) / 3; s.a[0] -= t; s.a[1] -= t; s.a[2] -= t; return s; }
DEV float dd(const Sym& s) { return s.a[0] * s.a[0] + s.a[1] * s.a[1] + s.a[2] * s.a[2] + 2 * (s.a[3] * s.a[3] + s.a[4] * s.a[4] + s.a[5] * s.a[5]); }
DEV float det(const Sym& s) { const float* a = s.a; return a[0] * (a[1] * a[2] - a[5] * a[5]) - a[3] * (a[3] * a[2] - a[5] * a[4]) + a[4] * (a[3] * a[5] - a[1] * a[4]); }
DEV float3 mul(const Sym& s, float3 v) { const float* a = s.a; return make_float3(a[0] * v.x + a[3] * v.y + a[4] * v.z, a[3] * v.x + a[1] * v.y + a[5] * v.z, a[4] * v.x + a[5] * v.y + a[2] * v.z); }
DEV Sym outer(float3 u) { return Sym{{u.x * u.x, u.y * u.y, u.z * u.z, u.x * u.y, u.x * u.z, u.y * u.z}}; }
DEV Sym outer2(float3 u, float3 v) { return Sym{{2 * u.x * v.x, 2 * u.y * v.y, 2 * u.z * v.z, u.x * v.y + u.y * v.x, u.x * v.z + u.z * v.x, u.y * v.z + u.z * v.y}}; }   // u v' + v u'
DEV float mises(const Sym& s) { return sqrtf(1.5f * dd(s)); }

// ------------------------------------------------------------------ grid look-up
DEV int node(const Grid& g, int f, int i, int j, int k) {
    return (g.slot[((f * g.bx + (i >> 2)) * g.by + (j >> 2)) * g.bz + (k >> 2)] << 6) | ((i & 3) << 4) | ((j & 3) << 2) | (k & 3);
}
struct Near {                                    // pool places of the blocks around a 3x3x3 stencil
    int s[2][2][2], bi, bj, bk;
    DEV Near(const Grid& g, int f, int ci, int cj, int ck) {
        bi = (ci - 1) >> 2; bj = (cj - 1) >> 2; bk = (ck - 1) >> 2;
        const int ei = ((ci + 1) >> 2) - bi, ej = ((cj + 1) >> 2) - bj, ek = ((ck + 1) >> 2) - bk;
        for (int a = 0; a < 2; a++) for (int b = 0; b < 2; b++) for (int c = 0; c < 2; c++)
            s[a][b][c] = a <= ei && b <= ej && c <= ek ? g.slot[((f * g.bx + bi + a) * g.by + bj + b) * g.bz + bk + c] << 6 : 0;
    }
    DEV int at(int i, int j, int k) const { return s[(i >> 2) - bi][(j >> 2) - bj][(k >> 2) - bk] | ((i & 3) << 4) | ((j & 3) << 2) | (k & 3); }
};
// The same for a loop over the stencil, chosen step by step and without an index into the table: a table with an index lives in memory, plain values stay in registers.
struct Slab4 { int a, b, c, d, i; }; struct Slab2 { int a, b, ij; };
DEV Slab4 row(const Near& n, int i) { const bool u = (i >> 2) > n.bi; return Slab4{u ? n.s[1][0][0] : n.s[0][0][0], u ? n.s[1][0][1] : n.s[0][0][1], u ? n.s[1][1][0] : n.s[0][1][0], u ? n.s[1][1][1] : n.s[0][1][1], (i & 3) << 4}; }
DEV Slab2 col(const Near& n, const Slab4& r, int j) { const bool u = (j >> 2) > n.bj; return Slab2{u ? r.c : r.a, u ? r.d : r.b, r.i | ((j & 3) << 2)}; }
DEV int spot(const Near& n, const Slab2& r, int k) { return ((k >> 2) > n.bk ? r.b : r.a) | r.ij | (k & 3); }
struct Ax { int c, e; float w[3], d[3], m; };    // knot interval, averaging cell, weights, node offsets, 1 / second moment
DEV int cellof(float x, const float* K, const int* lut, float inv) { int c = lut[(int)(x * inv)]; if (x >= K[c + 1]) c++; return c; }
DEV Ax axis(float x, const float* K, const float* X, const int* lut, float inv) {
    Ax a; const int c = cellof(x, K, lut, inv); const float k1 = K[c], k2 = K[c + 1], h = k2 - k1;
    const float l = (k2 - x) * (k2 - x) / ((k2 - K[c - 1]) * h), r = (x - k1) * (x - k1) / ((K[c + 2] - k1) * h);
    a.c = c; a.w[0] = l; a.w[1] = 1 - l - r; a.w[2] = r;
    for (int q = 0; q < 3; q++) a.d[q] = X[c - 1 + q] - x;
    a.m = 1 / (a.w[0] * a.d[0] * a.d[0] + a.w[1] * a.d[1] * a.d[1] + a.w[2] * a.d[2] * a.d[2]);
    a.e = x < X[c] ? c - 1 : c; return a;
}

// ------------------------------------------------------------------ bookkeeping, every few steps
// reach: longest way a particle may go before the next call, per unit of speed. Fast ones get more spare room around them.
__global__ void k_mark(int n, Part p, Grid g, float reach, int* flag, float* vmax) {
    ID; const unsigned q = INF(i); if (q & IDLE) return; const int f = (q >> 8) & 255;
    const float v = sqrtf(F(VX) * F(VX) + F(VY) * F(VY) + F(VZ) * F(VZ)), r = reach * v; if (v > *vmax) atomicMax((int*)vmax, __float_as_int(v));
    int lo[3], hi[3]; const float* K[3] = {g.kx, g.ky, g.kz}; const int* L[3] = {g.lx, g.ly, g.lz}; const int N[3] = {g.nx, g.ny, g.nz};
    for (int d = 0; d < 3; d++) {
        const float x = p.c[X + d][i]; const int c = cellof(x, K[d], L[d], g.inv); lo[d] = c - 2; hi[d] = c + 2;
        if (r > .9f * g.dx) { lo[d] = min(lo[d], cellof(fmaxf(x - r, K[d][1]), K[d], L[d], g.inv) - 1); hi[d] = max(hi[d], cellof(fminf(x + r, .5f * (K[d][N[d] - 2] + K[d][N[d] - 1])), K[d], L[d], g.inv) + 1); }
        lo[d] = max(lo[d], 0) >> 2; hi[d] = min(hi[d], N[d] - 1) >> 2;
    }
    for (int a = lo[0]; a <= hi[0]; a++) for (int b = lo[1]; b <= hi[1]; b++) for (int c = lo[2]; c <= hi[2]; c++) { const int m = ((f * g.bx + a) * g.by + b) * g.bz + c; if (!flag[m]) flag[m] = 1; }
}
#ifdef CHECK_ROOM
__global__ void k_lost(int n, Part p, Grid g, int* out) {   // particles that went further than expected since the last call
    ID; const unsigned q = INF(i); if (q & IDLE) return; const int cx = cellof(F(X), g.kx, g.lx, g.inv), cy = cellof(F(Y), g.ky, g.ly, g.inv), cz = cellof(F(Z), g.kz, g.lz, g.inv), f = (q >> 8) & 255;
    for (int a = -1; a < 2; a += 2) for (int b = -1; b < 2; b += 2) for (int c = -1; c < 2; c += 2) if (node(g, f, cx + a, cy + b, cz + c) < 64) { atomicAdd(out, 1); return; }
}
#endif
__global__ void k_slots(int n, const int* flag, int* slot, int* list) { ID; const int s = slot[i] + 1; if (flag[i]) { slot[i] = s; list[s] = i; } else slot[i] = 0; }
__global__ void k_cflag(int n, Grid g, int* cf) { ID; int c = 0; for (int f = 0; f < g.nf; f++) c += g.slot[f * g.nb3 + i] > 0; cf[i] = c > 1; }
__global__ void k_key(int n, Part p, Grid g, unsigned top, unsigned* key, unsigned* ord) {
    ID; const unsigned q = INF(i); ord[i] = i; if (q & IDLE) { key[i] = top; return; }
    key[i] = node(g, (q >> 8) & 255, cellof(F(X), g.kx, g.lx, g.inv), cellof(F(Y), g.ky, g.ly, g.inv), cellof(F(Z), g.kz, g.lz, g.inv));
}
// where each field starts among the sorted keys: the number of keys below its first block
__global__ void k_starts(int n, const unsigned* key, int count, const unsigned* first, int* out) { ID; int a = 0, b = count; while (a < b) { const int m = (a + b) / 2; if (key[m] < first[i]) a = m + 1; else b = m; } out[i] = a; }
__global__ void k_first(int n, const int* slot, int nb3, int* out) { ID; out[i] = slot[(size_t)i * nb3]; }
__global__ void k_touch(int n, Grid g, const int* clist, int* out) { ID; if (g.slot[g.hf * g.nb3 + clist[i]] > 0) *out = 1; }
#define AT_ONCE 8
struct Some { float* c[AT_ONCE]; };
// moves several columns at once, so the new order is read only once for all of them
template <int M> __global__ void k_gather(int n, int off, const unsigned* ord, Some a, Some b) { IDF; const unsigned o = ord[i]; for (int m = 0; m < M; m++) b.c[m][i] = a.c[m][o]; }
// which fields hold fibres or foam: only those use the columns in `Rare`
__global__ void k_rare(int n, Part p, int* out) { ID; const unsigned q = INF(i); const int k = MT[q & 255].kind; if (k == 1 || k == 3) { int* o = out + ((q >> 8) & 255); if (!*o) *o = 1; } }
__global__ void k_where(int n, const int* pid, int* where) { ID; where[pid[i]] = i; }
// momentum matrix used by the scatter step, from stored stress; for a start from rest or a new grid
__global__ void k_affine(int n, Part p, Grid g) {
    ID; if (INF(i) & IDLE) return; const float dt = g.dt[(INF(i) >> 8) & 255]; const Ax x = axis(F(X), g.kx, g.px, g.lx, g.inv), y = axis(F(Y), g.ky, g.py, g.ly, g.inv), z = axis(F(Z), g.kz, g.pz, g.lz, g.inv);
    const float q = dt * F(VOL) * F(J), a = q * x.m, b = q * y.m, c = q * z.m;
    const float pr = F(PR); F(C0) = -a * (F(S0) - pr); F(C1) = -a * F(S3); F(C2) = -a * F(S4); F(C3) = -b * F(S3); F(C4) = -b * (F(S1) - pr); F(C5) = -b * F(S5); F(C6) = -c * F(S4); F(C7) = -c * F(S5); F(C8) = -c * (F(S2) - pr);
}

// ------------------------------------------------------------------ sums on the grid
// Many threads add to the same grid values. Two whole numbers travel in one 64-bit addition, which takes half the memory operations of adding floats one by one.
// Whole numbers also add up to the same sum in any order, so a repeated run gives the same result.
// They count in shares of a cell full of the field's heaviest material (for momentum: moving at 1 km/s), in steps of 2^-25.
#ifndef FINE
#define FINE 33554432.f
#endif
typedef unsigned long long Pair;
DEV Pair pair(float a, float b) { return (Pair)(((long long)(int)rintf(a) << 32) + (int)rintf(b)); }
DEV int2 parts(Pair p) { const int lo = (int)(unsigned)p; return make_int2((int)(((long long)p - lo) >> 32), lo); }
DEV Pair join(int a, int b) { return (Pair)(((long long)a << 32) + b); }
DEV int4 whole(const float4& q) { const Pair* p = (const Pair*)&q; const int2 a = parts(p[0]), b = parts(p[1]); return make_int4(a.x, a.y, b.x, b.y); }
DEV void put(float4& q, int4 v) { Pair* p = (Pair*)&q; p[0] = join(v.x, v.y); p[1] = join(v.z, v.w); }

// ------------------------------------------------------------------ the step
// states saved by earlier versions hold the pressure apart from the momentum matrix
__global__ void k_press(int n, Part p, Grid g) {
    ID; if (INF(i) & IDLE) return; const float h = g.dt[(INF(i) >> 8) & 255] * F(VOL) * F(J) * F(PR); F(C0) += h * axis(F(X), g.kx, g.px, g.lx, g.inv).m; F(C4) += h * axis(F(Y), g.ky, g.py, g.ly, g.inv).m; F(C8) += h * axis(F(Z), g.kz, g.pz, g.lz, g.inv).m;
}
__global__ void k_clear(int n, int off, float4* gv, float* gm) { IDF; gm[64 + i] = 0; gv[64 + i] = make_float4(0, 0, 0, 0); }


// The sums over the 27 nodes. S: how often neighbours are added up, if known; MIX: a field of several materials
template <int S, bool MIX> DEV void spread(const Near& nb, const Ax& x, const Ax& y, const Ax& z, const float* ux, const float* uy, const float* uz, float m, float room, float full, float3 mv, float3 c0, float3 c1, float3 c2, int run, int steps, bool write, float4* gv, float* gm) {
    const unsigned all = 0xffffffffu;
#pragma unroll
    for (int a = 0; a < 3; a++) {
        const float3 va = mv + x.d[a] * c0; const Slab4 sa = row(nb, x.c - 1 + a);
#pragma unroll
        for (int b = 0; b < 3; b++) {
            const float3 vb = va + y.d[b] * c1; const float wab = ux[a] * uy[b]; const Slab2 sb = col(nb, sa, y.c - 1 + b);
#pragma unroll
            for (int c = 0; c < 3; c++) {
                const float w = wab * uz[c]; float q0 = w * (vb.x + z.d[c] * c2.x), q1 = w * (vb.y + z.d[c] * c2.y), q2 = w * (vb.z + z.d[c] * c2.z), q3 = w * m, q4 = w * room * full;
                
#pragma unroll
                for (int s = 0; s < (S ? S : 5); s++) { if (!S && s >= steps) break;
                    const int o = 1 << s; const bool take = run >= o;
                    const float t0 = __shfl_down_sync(all, q0, o), t1 = __shfl_down_sync(all, q1, o), t2 = __shfl_down_sync(all, q2, o), t3 = __shfl_down_sync(all, q3, o);
                    if (take) { q0 += t0; q1 += t1; q2 += t2; q3 += t3; }
                    if (MIX) { const float t4 = __shfl_down_sync(all, q4, o); if (take) q4 += t4; }
                }
                if (write) { const int at = spot(nb, sb, z.c - 1 + c); Pair* o = (Pair*)&gv[at]; atomicAdd(o, pair(q0, q1)); atomicAdd(o + 1, pair(q2, q3)); if (MIX) atomicAdd((int*)gm + at, (int)rintf(q4)); }
            }
        }
    }
}

// Particles are sorted by cell, so threads of a warp that share a cell are neighbours. They add their shares through register
// shuffles and only the first of each run writes. All threads must take part, so nothing returns early.
DEV void scatter(bool on, int f, const Ax& x, const Ax& y, const Ax& z, float m, float room, float3 mv, float3 c0, float3 c1, float3 c2, const Grid& g, float4* gv, float* gm) {
    const bool mixed = __any_sync(0xffffffffu, on && g.rho[f] == 0);   // only these need their volume added up
    int key = -1;
    if (on) key = ((f * g.nx + x.c) * g.ny + y.c) * g.nz + z.c; else c0 = c1 = c2 = mv = make_float3(0, 0, 0);
    const Near nb(g, f, x.c, y.c, z.c); const float unit = FINE / g.unit[f];
    const unsigned all = 0xffffffffu; const int lane = threadIdx.x & 31, prev = __shfl_up_sync(all, key, 1);
    const bool head = lane == 0 || prev != key; const unsigned heads = __ballot_sync(all, head), rest = lane == 31 ? 0u : heads >> (lane + 1);
    const int run = rest ? __ffs(rest) - 1 : 31 - lane; int steps = 0;
    while (steps < 5 && __any_sync(all, run >= (1 << steps))) steps++;
    const bool write = head && key >= 0;
    float ux[3], uy[3], uz[3]; for (int a = 0; a < 3; a++) { ux[a] = unit * x.w[a] / g.wx[x.c - 1 + a]; uy[a] = y.w[a] / g.wy[y.c - 1 + a]; uz[a] = z.w[a] / g.wz[z.c - 1 + a]; }
#ifdef NOFIX
    if (true) { if (mixed) spread<0, true>(nb, x, y, z, ux, uy, uz, m, room, g.unit[f], mv, c0, c1, c2, run, steps, write, gv, gm); else spread<0, false>(nb, x, y, z, ux, uy, uz, m, room, g.unit[f], mv, c0, c1, c2, run, steps, write, gv, gm); return; }
#endif
    if (mixed) spread<0, true>(nb, x, y, z, ux, uy, uz, m, room, g.unit[f], mv, c0, c1, c2, run, steps, write, gv, gm);
    else if (steps <= 3) spread<3, false>(nb, x, y, z, ux, uy, uz, m, room, g.unit[f], mv, c0, c1, c2, run, steps, write, gv, gm);
    else spread<0, false>(nb, x, y, z, ux, uy, uz, m, room, g.unit[f], mv, c0, c1, c2, run, steps, write, gv, gm);
}

__global__ void k_p2g(int n, int off, Part p, Grid g, float4* gv, float* gm) {
    const int t = off + blockIdx.x * blockDim.x + threadIdx.x, i = min(t, n - 1); const unsigned q = INF(i); const bool on = t < n && !(q & IDLE);
    // particles that are out of play may be anywhere, so they get a place that is always on the grid
    const Ax x = axis(on ? F(X) : g.px[4], g.kx, g.px, g.lx, g.inv), y = axis(on ? F(Y) : g.py[4], g.ky, g.py, g.ly, g.inv), z = axis(on ? F(Z) : g.pz[4], g.kz, g.pz, g.lz, g.inv); const float vol = F(VOL), m = on ? vol * MT[q & 255].rho : 0;
    scatter(on, (q >> 8) & 255, x, y, z, m, on ? vol * F(J) : 0, m * make_float3(F(VX), F(VY), F(VZ)), make_float3(F(C0), F(C1), F(C2)), make_float3(F(C3), F(C4), F(C5)), make_float3(F(C6), F(C7), F(C8)), g, gv, gm);
}

// mirror planes. ax 0: x plane over (field, j, k); ax 1: y plane over (field, i, k)
__global__ void k_fold(int n, int off, Grid g, int ax, int unfold, float4* gv, float* gm) {
    IDF; const int nu = ax ? g.nx : g.ny, f = i / (nu * g.nz), u = i / g.nz % nu, k = i % g.nz, s = ax ? g.sy : g.sx;
    const int a = ax ? node(g, f, u, s - 1, k) : node(g, f, s - 1, u, k), b = ax ? node(g, f, u, s + 1, k) : node(g, f, s + 1, u, k), c = ax ? node(g, f, u, s, k) : node(g, f, s, u, k);
    const float mx = ax ? 1.f : -1.f, my = ax ? -1.f : 1.f;
    if (!unfold) {
        int* vol = (int*)gm; const int kx = ax ? 1 : -1, ky = -kx;
        if (b >= 64 && a >= 64) { const int4 q = whole(gv[a]), r = whole(gv[b]); put(gv[b], make_int4(r.x + kx * q.x, r.y + ky * q.y, r.z + q.z, r.w + q.w)); vol[b] += vol[a]; }
        if (c >= 64) { const int4 q = whole(gv[c]); put(gv[c], make_int4(ax ? 2 * q.x : 0, ax ? 0 : 2 * q.y, 2 * q.z, 2 * q.w)); vol[c] *= 2; }
        if (a >= 64) { const int4 q = b >= 64 ? whole(gv[b]) : make_int4(0, 0, 0, 0); put(gv[a], make_int4(kx * q.x, ky * q.y, q.z, q.w)); }
        return;
    }
    if (a >= 64) { const float4 q = b >= 64 ? gv[b] : make_float4(0, 0, 0, 0); gv[a] = make_float4(mx * q.x, my * q.y, q.z, q.w); }
}
__global__ void k_normalize(int n, int off, Grid g, const int* list, float4* gv, float* gm, float2* pc) {
    IDF; const int m = 64 + i, f = list[1 + (i >> 6)] / g.nb3; const int blk = list[1 + (i >> 6)] % g.nb3, l = i & 63; const int4 n4 = whole(gv[m]);
    const float size = g.wx[((blk / (g.by * g.bz)) << 2) + (l >> 4)] * g.wy[((blk / g.bz % g.by) << 2) + ((l >> 2) & 3)] * g.wz[((blk % g.bz) << 2) + (l & 3)], k = size * g.unit[f] / FINE;      // back to mass and momentum
    const float4 q = make_float4(k * n4.x, k * n4.y, k * n4.z, k * max(n4.w, 0)); if (g.rho[f] == 0) gm[m] = ((int*)gm)[m] * (size / FINE);
    if (g.rho[f] > 0 && q.w > 1e-12f) { const int2 a = parts(*(Pair*)&pc[m]); gm[m] = q.w / (g.rho[f] * (1 + (a.y > 0 ? fmaxf((float)a.x / a.y, 0) * 4 * g.stiff[f] / g.bulk[f] : 0))); }     // volume under pressure
    pc[m] = make_float2(0, 0);
    if (q.w > 1e-12f) { const float s = (g.damp > 0 ? expf(-g.damp * g.dt[f]) : 1) / q.w; gv[m] = make_float4(q.x * s, q.y * s, q.z * s, q.w); } else gv[m] = make_float4(0, 0, 0, 0);
}
__global__ void k_twin(int n, int off, Grid g, int ax, float* gm) {      // volumes beyond a mirror plane
    IDF; const int nu = ax ? g.nx : g.ny, f = i / (nu * g.nz), u = i / g.nz % nu, k = i % g.nz, s = ax ? g.sy : g.sx, a = ax ? node(g, f, u, s - 1, k) : node(g, f, s - 1, u, k), b = ax ? node(g, f, u, s + 1, k) : node(g, f, s + 1, u, k); if (a >= 64) gm[a] = b >= 64 ? gm[b] : 0;
}
DEV float3 grad(const Grid& g, const float* gm, int f, int i, int j, int k) {      // direction in which a field's volume fraction rises
    return make_float3((gm[node(g, f, i + 1, j, k)] / g.wx[i + 1] - gm[node(g, f, i - 1, j, k)] / g.wx[i - 1]) * g.wx[i] / (g.px[i + 1] - g.px[i - 1]),
                       (gm[node(g, f, i, j + 1, k)] / g.wy[j + 1] - gm[node(g, f, i, j - 1, k)] / g.wy[j - 1]) * g.wy[j] / (g.py[j + 1] - g.py[j - 1]),
                       (gm[node(g, f, i, j, k + 1)] / g.wz[k + 1] - gm[node(g, f, i, j, k - 1)] / g.wz[k - 1]) * g.wz[k] / (g.pz[k + 1] - g.pz[k - 1]));
}
// store of the glue between two layers, -1 if they are not neighbours. Three stores are enough, because glue three layers on is out of reach.
DEV int pairid(const Grid& g, int a, int b) { const int lo = min(a, b), hi = max(a, b); if (lo < 1 || (g.hf && hi == g.grp[g.hf])) return -1; return hi - lo == 1 ? (lo - 1) % 3 : g.ng == 3 && hi - lo == 2 ? 2 : -1; }

// resistance of soft matter to a small piece pushed through it, at the nodes near its particles
__global__ void k_tough(int n, Part p, Grid g, const int* cslot, float* gs) {
    ID; const unsigned q = INF(i); if ((q & (IDLE | FAIL)) || g.fill[(q >> 8) & 255] <= 1) return; const Mat& mt = MT[q & 255]; const float s = 3.5f * (mt.A + .5f * mt.B);      // pressure to open a hole, about 3.5 times the flow stress
    const Ax x = axis(F(X), g.kx, g.px, g.lx, g.inv), y = axis(F(Y), g.ky, g.py, g.ly, g.inv), z = axis(F(Z), g.kz, g.pz, g.lz, g.inv);
    for (int a = x.e; a < x.e + 2; a++) for (int b = y.e; b < y.e + 2; b++) for (int c = z.e; c < z.e + 2; c++) {
        const int m = cslot[((a >> 2) * g.by + (b >> 2)) * g.bz + (c >> 2)] - 1; if (m < 0) continue; float* o = gs + m * 64 + (((a & 3) << 4) | ((b & 3) << 2) | (c & 3)); if (*o < s) atomicMax((int*)o, __float_as_int(s));
    }
}
// how full the fullest cell nearby is with this body
DEV float peak(const Grid& g, const float* gm, int f, int i, int j, int k) {
    float p = 0; for (int u = -1; u < 2; u++) for (int v = -1; v < 2; v++) for (int w = -1; w < 2; w++) p = fmaxf(p, gm[node(g, f, i + u, j + v, k + w)] / (g.wx[i + u] * g.wy[j + v] * g.wz[k + w])); return p;
}
__global__ void k_contact(int n, Grid g, float dt, const int* clist, float4* gv, const float* gm, int bonds, const float* gb, float* gl, int nc, const float* gs) {
    ID; const int blk = clist[i >> 6], l = i & 63, ii = ((blk / (g.by * g.bz)) << 2) + (l >> 4), j = ((blk / g.bz % g.by) << 2) + ((l >> 2) & 3), k = ((blk % g.bz) << 2) + (l & 3);
    if (ii < 1 || j < 1 || k < 1 || ii > g.nx - 2 || j > g.ny - 2 || k > g.nz - 2) return;
    const float size = g.wx[ii] * g.wy[j] * g.wz[k];
    float full = 0; for (int f = 0; f < g.nf; f++) { const int m = (g.slot[f * g.nb3 + blk] << 6) | l; if (m >= 64) full += gm[m] / size; }     // how full the cell is, all bodies together
    for (int sweep = 0; sweep < 2; sweep++) for (int a = 0; a < g.nf - 1; a++) {
        const int na = (g.slot[a * g.nb3 + blk] << 6) | l; if (na < 64) continue;
        const float ma = gv[na + g.at[a]].w; if (ma <= 1e-12f) continue;
        for (int b = a + 1; b < g.nf; b++) {
            const int nb = (g.slot[b * g.nb3 + blk] << 6) | l; if (nb < 64) continue;
            const float mb = gv[nb + g.at[b]].w; if (mb <= 1e-12f) continue;
            const float4 qa = gv[na + g.at[a]], qb = gv[nb + g.at[b]]; float3 va = make_float3(qa.x, qa.y, qa.z), vb = make_float3(qb.x, qb.y, qb.z);
            const float3 rel = va - vb; const float mr = ma * mb / (ma + mb); bool bonded = false; float3 imp = make_float3(0, 0, 0);
            const float3 da = grad(g, gm, a, ii, j, k), db = grad(g, gm, b, ii, j, k), nn = norm(da - db); const float vn = dot(rel, nn);
            if (const int pr = bonds ? pairid(g, g.grp[a], g.grp[b]) : -1; pr >= 0) {
                const int q = pr * nc * 64 + i; const float s = gb[q];
                if (s > 0) {
                    const float3 tr = vn < 0 ? rel - vn * nn : rel; const float load = 2.5f * mr * len(tr) / (fmaxf(g.dt[a], g.dt[b]) * g.wx[ii] * g.wy[j]) / s;   // the interface load is shared by about 2.5 node layers
                    if (sweep == 0) gl[q] = fmaxf(gl[q], load);
                    if (load < 1) { bonded = true; imp = -mr * rel; }
                }
            }
            if (!bonded) {
                const float fa = gm[na] / size, fb = gm[nb] / size; float lim = fmaxf(g.fill[a], g.fill[b]);
                if (gs && lim > 1 && (g.fill[a] > 1) != (g.fill[b] > 1)) {
                    // A piece too small to fill a cell never makes contact the usual way. It feels the drag and the strength of the flesh, by its own size.
                    const bool sa = g.fill[a] > 1; const int f = sa ? b : a; float lump = 0; for (int u = -1; u < 2; u++) for (int v = -1; v < 2; v++) for (int w = -1; w < 2; w++) lump += gm[node(g, f, ii + u, j + v, k + w)];
                    const float part = clampf(3 - 2 * lump / size, 0, 1), vs = len(rel);
                    if (part > 0 && vs > 1e-6f) {
                        const float vol = gm[sa ? nb : na], d = cbrtf(1.91f * fmaxf(lump, 1e-9f)), rc = (sa ? mb : ma) / fmaxf(vol, 1e-12f), rs = (sa ? ma : mb) / fmaxf(gm[sa ? na : nb], 1e-12f);
                        const float rate = part * fminf(sa ? fa : fb, 1) * (.375f * rs * vs + 1.5f * gs[i] / vs) / (rc * d);      // drag coefficient .5
                        imp = -(1 - expf(-dt * rate)) * mr * rel; goto apply;
                    }
                }
                if (lim > 1 && (g.fill[a] > 1) != (g.fill[b] > 1) && full > .75f && full < lim) {
                    // Touching late is right for a solid mass of flesh. A torn film never fills a cell that far and would end up inside the bullet, so it touches like anything else.
                    lim = .75f + (lim - .75f) * fminf(peak(g, gm, g.fill[a] > 1 ? a : b, ii, j, k), 1);
                } else if (lim <= 1 && full < lim) {
                    // Loose grains never fill a cell either. Next to something solid they touch its face early, so that it pushes them along and does not take them in.
                    // Among themselves they hit each other as often as grains of their size and number would.
                    const float pa = peak(g, gm, a, ii, j, k), pb = peak(g, gm, b, ii, j, k), loose = clampf(2 - 2.5f * fminf(pa, pb), 0, 1), both = clampf(2 - 2.5f * fmaxf(pa, pb), 0, 1); lim -= .4f * loose;
                    if (both > 0 && full < lim) { imp = -(1 - expf(-dt * both * 1.5f * full * len(rel) / (.5f * g.dx))) * mr * rel; goto apply; }
                }
                if (full < lim) continue;
                if (fmaxf(fa, fb) > .8f && g.dx * len(fa > fb ? da : db) < .15f * size) { imp = -mr * rel; goto apply; }   // crumbs inside another body go along with it
                const float want = fminf(.05f * fmaxf(full - fmaxf(1.05f, lim), 0) * g.wz[k] / dt, .1f);        // bodies that overlap already are moved apart, at up to 100 m/s
                if (vn >= want) continue;
                const float jn = mr * (want - vn); const float3 vt = rel - vn * nn; const float lt = len(vt); imp = jn * nn;
                if (lt > 1e-9f) imp = imp - (fminf(g.mu * jn, mr * lt) / lt) * vt;
            }
            apply: va = va + (1 / ma) * imp; vb = vb - (1 / mb) * imp; gv[na + g.at[a]] = make_float4(va.x, va.y, va.z, ma); gv[nb + g.at[b]] = make_float4(vb.x, vb.y, vb.z, mb);
        }
    }
}
__global__ void k_edges(int n, int off, Grid g, const int* list, float4* gv) {
    IDF; const int full = list[1 + (i >> 6)]; if (full < g.nb3) return;                  // the bullet's field
    const int blk = full % g.nb3, l = i & 63, ii = ((blk / (g.by * g.bz)) << 2) + (l >> 4), j = ((blk / g.bz % g.by) << 2) + ((l >> 2) & 3), k = ((blk % g.bz) << 2) + (l & 3);
    if (g.mask[ii * g.ny + j] && g.pz[k] < g.cz1) { float4 q = gv[64 + i]; if (g.clamp == 1) q.x = q.y = q.z = 0; else q.z = fminf(q.z, 0); gv[64 + i] = q; }   // on a frame: cannot move back, may slide or lift
}
__global__ void k_zero(int n, float* a) { ID; a[i] = 0; }
__global__ void k_bond_p2g(int n, Part p, Grid g, const int* where, const int* idx, const float* bs, const int* pair, const int* cslot, int nc, float* gb) {
    ID; const float s = bs[i]; if (s <= 0) return; const int t = i;
    { const int i = where[idx[t]]; if (INF(i) & IDLE) return;
      const int cx = cellof(F(X), g.kx, g.lx, g.inv), cy = cellof(F(Y), g.ky, g.ly, g.inv), cz = cellof(F(Z), g.kz, g.lz, g.inv);
      for (int a = cx - 1; a < cx + 2; a++) for (int b = cy - 1; b < cy + 2; b++) for (int c = cz - 1; c < cz + 2; c++) {
          const int q = cslot[((a >> 2) * g.by + (b >> 2)) * g.bz + (c >> 2)] - 1; if (q < 0) continue;
          float* o = gb + (pair[t] * nc + q) * 64 + (((a & 3) << 4) | ((b & 3) << 2) | (c & 3)); if (*o < s) atomicMax((int*)o, __float_as_int(s));
      } }
}
__global__ void k_bond_break(int n, Part p, Grid g, const int* where, const int* idx, float* bs, const int* pair, const int* cslot, int nc, const float* gl) {
    ID; if (bs[i] <= 0) return; const int t = i;
    { const int i = where[idx[t]]; const unsigned f = INF(i); if (f & IDLE) return;
      const int a = cellof(F(X), g.kx, g.lx, g.inv), b = cellof(F(Y), g.ky, g.ly, g.inv), c = cellof(F(Z), g.kz, g.lz, g.inv), q = cslot[((a >> 2) * g.by + (b >> 2)) * g.bz + (c >> 2)] - 1;
      if ((f & FAIL) || (q >= 0 && gl[(pair[t] * nc + q) * 64 + (((a & 3) << 4) | ((b & 3) << 2) | (c & 3))] > 1)) bs[t] = 0; }
}

// Gather and material update in one pass, so that velocity gradients never travel to memory and back.
// Volume change and pressure are averaged over the 8 or so particles that shared a cell when they were last sorted, to avoid volumetric locking. Such a group sits
// side by side in memory, so it is added up in the memory the threads of a block share. `label` tells the groups apart.
// full: also store stress and pressure, needed for recording and before a new block layout
// GO: go straight on to the next scatter, into a second grid. Then velocity and momentum matrix never leave the registers either.
template <bool GO> __global__ void k_update(int n, int off, Part p, Grid g, const unsigned* label, const float4* gv, float2* pnext, int full, float4* out, float* gm, long long* watch) {
    const int t0 = off + blockIdx.x * blockDim.x + threadIdx.x, i = min(t0, n - 1); unsigned info = INF(i); bool on = t0 < n && !(info & IDLE); const int f = (info >> 8) & 255; const float dt = g.dt[f];
    // number the groups of this block: 0 for the first, one more at every change of label. Loose debris can have a group for every particle.
    __shared__ long long amount[256], total[256]; __shared__ int heads[9]; const int warp = threadIdx.x >> 5, lane = threadIdx.x & 31; amount[threadIdx.x] = total[threadIdx.x] = 0;
    const bool lead = threadIdx.x == 0 || label[i - (t0 < n)] != label[i]; const unsigned leads = __ballot_sync(0xffffffffu, lead); if (lane == 0) heads[warp] = __popc(leads);
    __syncthreads(); int team = __popc(leads << (31 - lane)) - 1; for (int w = 0; w < warp; w++) team += heads[w]; const float cell = 1 / (g.dx * g.dx * g.dx);
    float3 v = make_float3(0, 0, 0), c0 = v, c1 = v, c2 = v; float div = 0; const float vj0 = F(VOL) * F(J);
    if (on) {
        const Ax x = axis(F(X), g.kx, g.px, g.lx, g.inv), y = axis(F(Y), g.ky, g.py, g.ly, g.inv), z = axis(F(Z), g.kz, g.pz, g.lz, g.inv);
        const Near nb(g, f, x.c, y.c, z.c); 
        for (int a = 0; a < 3; a++) for (int b = 0; b < 3; b++) {
            const Slab2 sb = col(nb, row(nb, x.c - 1 + a), y.c - 1 + b); const float wab = x.w[a] * y.w[b]; float3 s = make_float3(0, 0, 0), r = s;
            for (int c = 0; c < 3; c++) { const float4 o = gv[spot(nb, sb, z.c - 1 + c)]; const float w = wab * z.w[c]; const float3 u = make_float3(o.x * w, o.y * w, o.z * w); s = s + u; r = r + z.d[c] * u; }
            v = v + s; c0 = c0 + x.d[a] * s; c1 = c1 + y.d[b] * s; c2 = c2 + r;
        }
        c0 = x.m * c0; c1 = y.m * c1; c2 = z.m * c2;

        div = c0.x + c1.y + c2.z; atomicAdd((Pair*)&amount[team], (Pair)(long long)(clampf(div * dt, -.25f, .25f) * vj0 * cell * 1.1e9f)); atomicAdd((Pair*)&total[team], (Pair)(long long)(vj0 * cell * 1.6e7f));
    }
    __syncthreads(); if (on && total[team] > 0) div = (float)amount[team] / (float)total[team] * (1.6e7f / 1.1e9f) / dt;
    __syncthreads(); amount[threadIdx.x] = total[threadIdx.x] = 0; __syncthreads();
    Sym s; Ax ax, ay, az; bool gone = false; float press = 0, J1 = 1, X1 = 0, Y1 = 0, Z1 = 0;
    if (on) {
    X1 = F(X) + dt * v.x; Y1 = F(Y) + dt * v.y; Z1 = F(Z) + dt * v.z;
    if (g.sx >= 0 && X1 < g.px[g.sx]) X1 = 2 * g.px[g.sx] - X1;
    if (g.sy >= 0 && Y1 < g.py[g.sy]) Y1 = 2 * g.py[g.sy] - Y1;
        if (!GO) { F(VX) = v.x; F(VY) = v.y; F(VZ) = v.z; } F(X) = X1; F(Y) = Y1; F(Z) = Z1;
        if (!(X1 > g.kx[3] && Y1 > g.ky[3] && Z1 > g.kz[3] && X1 < g.kx[g.nx - 4] && Y1 < g.ky[g.ny - 4] && Z1 < g.kz[g.nz - 4])) { INF(i) = info | DEAD; on = false; gone = true; }
    }
    if (on) {
    ax = axis(X1, g.kx, g.px, g.lx, g.inv); ay = axis(Y1, g.ky, g.py, g.ly, g.inv); az = axis(Z1, g.kz, g.pz, g.lz, g.inv);
    const Mat& mt = MT[info & 255]; const float vol = F(VOL);
    const float l00 = c0.x, l10 = c0.y, l20 = c0.z, l01 = c1.x, l11 = c1.y, l21 = c1.z, l02 = c2.x, l12 = c2.y, l22 = c2.z;
    const float hl = fminf(fmaxf(g.kx[ax.c + 1] - g.kx[ax.c], g.ky[ay.c + 1] - g.ky[ay.c]), F(WMAX));        // local cell size, or the particle's own if that is finer
    div = clampf(div, -.2f / dt, .2f / dt);
    const float Jold = F(J); J1 = clampf(Jold * (1 + dt * div), .35f, 3.f);
    // elastic strain, volume-free part
    Sym be;
    {
        float f[3][3] = {{1 + dt * l00, dt * l01, dt * l02}, {dt * l10, 1 + dt * l11, dt * l12}, {dt * l20, dt * l21, 1 + dt * l22}};
        const float df = f[0][0] * (f[1][1] * f[2][2] - f[1][2] * f[2][1]) - f[0][1] * (f[1][0] * f[2][2] - f[1][2] * f[2][0]) + f[0][2] * (f[1][0] * f[2][1] - f[1][1] * f[2][0]);
        const float s = rcbrtf(fmaxf(df, .2f)); for (auto& r : f) for (float& v : r) v *= s;
        const float b0 = F(B0), b1 = F(B1), b2 = F(B2), b3 = F(B3), b4 = F(B4), b5 = F(B5); float m[3][3];
        for (int r = 0; r < 3; r++) { m[r][0] = f[r][0] * b0 + f[r][1] * b3 + f[r][2] * b4; m[r][1] = f[r][0] * b3 + f[r][1] * b1 + f[r][2] * b5; m[r][2] = f[r][0] * b4 + f[r][1] * b5 + f[r][2] * b2; }
        auto e = [&](int r, int c) { return m[r][0] * f[c][0] + m[r][1] * f[c][1] + m[r][2] * f[c][2]; };
        be = Sym{{e(0, 0), e(1, 1), e(2, 2), e(0, 1), e(0, 2), e(1, 2)}}; be = rcbrtf(fmaxf(det(be), 1e-3f)) * be;
    }
    s = mt.G * devi(be); float q = mises(s) + 1e-12f; const float mub = tr(be) / 3, G3 = 3 * mt.G * mub;
    float T = F(T_), ep = F(EP), D = F(D_), work = 0; const float T0 = T, ep0 = ep, D0 = D; bool fail = info & FAIL; const bool fail0 = fail;
    const float mu = 1 / J1 - 1, r0 = F(RATE), rate = fmaxf(r0, 1e-6f), lr = logf(fmaxf(rate * 1e6f, 1.f)); float dep = 0, Yl = 0; Sym extra = diag(0);

    float spent = 0;       // what hot material gives up when it swells until it is free of pressure. Broken pieces do that again and again, so it has to come out of their heat
    if (mt.kind <= 1) {
        const float eth = mt.gamma * mt.rho * mt.cp * (T - 293), swell = clampf(eth / mt.K, 0, .6f); spent = .5f * fmaxf(eth, 0) * swell / (1 - swell);
        if (mu > 0) { const float den = fmaxf(1 - (mt.s - 1) * mu, .25f); press = mt.K * mu * (1 + (1 - .5f * mt.gamma) * mu) / (den * den) + eth; } else press = mt.K * mu + eth;
    }
    if (mt.kind == 0) {
        const float ts = clampf((T - 293) / (mt.Tm - 293), 0, 1), rf = 1 + mt.C * lr, tf = ts > 0 ? 1 - powf(ts, mt.m) : 1.f, e0 = fmaxf(ep, 1e-5f), en = powf(e0, mt.n);
        Yl = (mt.A + mt.B * en) * rf * tf; float H = fminf(mt.B * mt.n * en / e0 * rf * tf, mt.G);
        if (fail) Yl = H = 0;
        if (q > Yl) { dep = (q - Yl) / (G3 + H); Yl = fminf(Yl + H * dep, q); }
        if (!fail) {
            const float tri = clampf(-press / q, -1.5f, 1.5f);
            if (dep > 0) {
                const float ef = (mt.D1 + mt.D2 * expf(mt.D3 * tri)) * (1 + mt.D4 * lr) * (1 + mt.D5 * ts); float loc = 1;
                if (mt.asb > 0 && ts > 0) {
                    // (shear-dominated states only) as thermal softening catches up with hardening, strain concentrates in a band thinner than a cell
                    const float hard = mt.B * mt.n * en / e0 * tf, therm = (mt.A + mt.B * en) * mt.m * powf(ts, mt.m - 1) / (mt.Tm - 293) * .9f * Yl / (mt.rho * mt.cp);
                    loc = 1 + (fmaxf(2 * hl / mt.asb, 1) - 1) * fminf(therm / fmaxf(hard, 1e-6f), 1) * clampf(1 - 3 * tri, 0, 1);
                }
                D += loc * dep / clampf(ef, mt.D2 > 0 ? fminf(.02f, mt.D2) : .02f, 50); // carbide fails at far less than 2 %
            }
            if (D >= 1 || press < -mt.spall) { fail = true; D = 1; Yl = 0; }
        }
        if (fail && press < 0) { press = 0; if (J1 > 1) { T -= spent / (mt.rho * mt.cp); work -= spent; J1 = 1; } }
    } else if (mt.kind == 1) {
        float3 a1 = make_float3(F(A10), F(A11), F(A12)), a2 = make_float3(F(A20), F(A21), F(A22));
        auto grow = [&](float3 a) { return a + dt * make_float3(l00 * a.x + l01 * a.y + l02 * a.z, l10 * a.x + l11 * a.y + l12 * a.z, l20 * a.x + l21 * a.y + l22 * a.z); };
        a1 = grow(a1); a2 = grow(a2); const float l1 = len(a1), l2 = len(a2); const float3 d1 = (1 / fmaxf(l1, 1e-6f)) * a1, d2 = (1 / fmaxf(l2, 1e-6f)) * a2;
        const int old = (int)F(AUX); int flags = old; const float melt = clampf((T - 293) / (mt.Tm - 293), 0, 1), soft = 1 - melt * melt, rc = mt.rho * mt.cp; float e1 = l1 - 1, e2 = l2 - 1;
        // fibres: linear up to strength xt, then pseudo-ductile (splitting, slip) until strain ef
        const float fa = F(FE0), fb = F(FE1), ey = mt.xt / mt.Ef * soft; float f0 = fa, f1 = fb;
        if (e1 > ey && !(flags & 1)) { f0 += e1 - ey; work += mt.xt * soft * (e1 - ey); T += .9f * mt.xt * soft * (e1 - ey) / rc; a1 = ((1 + ey) / l1) * a1; e1 = ey; }
        if (e2 > ey && !(flags & 2)) { f1 += e2 - ey; work += mt.xt * soft * (e2 - ey); T += .9f * mt.xt * soft * (e2 - ey) / rc; a2 = ((1 + ey) / l2) * a2; e2 = ey; }
        // strain peaks at the projectile's edge grow as cells shrink, so the failure strain is tied to the cell size (reference 0.5 mm)
        const float efl = mt.ef * powf(.5f / hl, mt.efn);
        if (f0 + e1 > efl) flags |= 1;
        if (f1 + e2 > efl) flags |= 2;
        if ((flags & 1) > (old & 1)) work += .5f * mt.Ef * e1 * e1;
        if ((flags & 2) > (old & 2)) work += .5f * mt.Ef * e2 * e2;
        if (!(flags & 1)) extra = extra + fmaxf(mt.Ef * e1 * soft, -mt.xc) * outer(d1);
        if (!(flags & 2)) extra = extra + fmaxf(mt.Ef * e2 * soft, -mt.xc) * outer(d2);
        if (flags & 1) a1 = d1;                                        // a broken direction only needs its heading; its length would grow without bound
        if (flags & 2) a2 = d2;
        F(A10) = a1.x; F(A11) = a1.y; F(A12) = a1.z; F(A20) = a2.x; F(A21) = a2.y; F(A22) = a2.z;
        if (flags != old) F(AUX) = (float)flags;
        if (f0 != fa) F(FE0) = f0;
        if (f1 != fb) F(FE1) = f1;
        const float3 nz = norm(cross(d1, d2)); const float szz = dot(nz, mul(s, nz)) - press;
        // plies let go gradually: tension across them fades as they open, and the energy spent per area is gic at any cell size
        const float opm = 2 * mt.gic / (mt.zt * g.dx), op = F(OP), cap0 = mt.zt * fmaxf(1 - op / fmaxf(opm, 1e-6f), 0);
        if (!fail && szz > cap0) { const float dop = (szz - cap0) / (mt.K + 1.333f * mt.G); F(OP) = op + dop; work += cap0 * dop; press += szz - cap0; J1 /= 1 + dop; if (op + dop >= opm) fail = true; }
        if (flags == 3) fail = true;
        if (!fail && mt.ti < mt.A) {
            // plies slide over each other long before the matrix yields within a ply
            const float3 u2 = cross(nz, d1), sn = mul(s, nz); const float t13 = dot(d1, sn), t23 = dot(u2, sn), capi = (mt.ti + .05f * fmaxf(press, 0)) * soft, tt = sqrtf(t13 * t13 + t23 * t23);
            if (tt > capi) {
                const float kk = 1 - capi / tt; s = s + (-kk * t13) * outer2(d1, nz) + (-kk * t23) * outer2(u2, nz); be = (1 / mt.G) * s + diag(mub); q = mises(s) + 1e-12f;
                const float w = capi * (tt - capi) / mt.G; work += w; T += .9f * w / rc; ep += (tt - capi) / (1.732f * mt.G);
            }
        }
        // matrix: pressure strengthened shear flow; delaminated matrix keeps friction only
        Yl = fminf((mt.A + .05f * fmaxf(press, 0)) * soft * 1.732f, .3f * mt.G);
        if (fail) {
            Yl = fminf(.1f * fmaxf(press, 0) * soft + .002f, .3f * mt.G);
            // delamination frees sliding between plies, but each ply keeps its in-plane shear strength
            const float3 o2 = cross(nz, d1); const float t12 = dot(d1, mul(s, o2)); const Sym ip = outer2(d1, o2); Sym r = s + (-t12) * ip; const float qr = mises(r) + 1e-12f, cap = mt.A * soft, t12c = clampf(t12, -cap, cap);
            s = fminf(Yl / qr, 1) * r + t12c * ip; be = (1 / mt.G) * s + diag(mub);
            const float w = Yl * fmaxf(qr - Yl, 0) / G3 + cap * fabsf(t12 - t12c) / mt.G; work += w; T += .9f * w / rc; ep += fmaxf(qr - Yl, 0) / G3 + fabsf(t12 - t12c) / (1.732f * mt.G); Yl = q;
        }
        if (q > Yl) dep = (q - Yl) / G3;
        if (fail && press < 0) { press = 0; if (J1 > 1) { T -= spent / (mt.rho * mt.cp); work -= spent; J1 = 1; } }
        D = .34f * fail + .33f * (flags & 1) + .165f * (flags & 2);
    } else if (mt.kind == 2) {
        press = mt.K * mu; if (mu > 0) press += mt.K2 * mu * mu + mt.K3 * mu * mu * mu;
        const float tl = mt.jT * (1 - D); if (press < -tl) { press = -tl; D = fminf(D + .05f, 1); if (D >= 1) J1 = fminf(J1, 1); }
        const float ps = press / mt.phel, tt = mt.jT / mt.phel, rf = 1 + mt.C * lr, si = mt.A * powf(fmaxf(ps + tt, 1e-6f), mt.jN) * rf, sf = mt.B * powf(fmaxf(ps, 1e-6f), mt.jM) * rf;
        Yl = fmaxf((si - D * (si - sf)) * mt.hel, 0);
        if (q > Yl) { dep = (q - Yl) / G3; D = fminf(D + dep / fmaxf(mt.D1 * powf(fmaxf(ps + tt, 1e-6f), mt.D2), 1e-5f), 1); }
        if (D >= 1) fail = true;
    } else {
        float Je = F(AUX) * (1 + dt * div); press = mt.K * (1 / fmaxf(Je, .05f) - 1); const float over = fmaxf((3 * mt.lock - J1) / (3 * mt.lock), 0), pcr = mt.plateau + mt.Ks * over * over;
        if (press > pcr) { work += pcr * fmaxf(-div, 0) * dt * J1; press = pcr; Je = 1 / (1 + pcr / mt.K); } else if (press < -mt.plateau) { press = -mt.plateau; Je = 1 / (1 - mt.plateau / mt.K); }
        F(AUX) = Je; Yl = mt.A; if (q > Yl) dep = (q - Yl) / G3;
    }

    if (q > Yl) { const float k = Yl / q, t = tr(be) / 3; s = k * s; be = k * devi(be) + diag(t); }
    if (dep > 0) { const float w = Yl * dep; T += .9f * w / (mt.rho * mt.cp); work += w; ep += dep; }
    F(RATE) = .9f * r0 + .1f * dep / dt;
    if (div < 0) { const float d = -div * hl; press += mt.rho / J1 * d * (1.5f * d + .1f * sqrtf(mt.K / mt.rho)); }
    F(B0) = be.a[0]; F(B1) = be.a[1]; F(B2) = be.a[2]; F(B3) = be.a[3]; F(B4) = be.a[4]; F(B5) = be.a[5]; F(J) = J1;
    if (work != 0) F(W_) += work * vol;                                // memory traffic is the limit: write back only what changed
    if (ep != ep0) F(EP) = ep;
    if (T != T0) F(T_) = T;
    if (D != D0) F(D_) = D;
    if (fail != fail0) INF(i) = info | FAIL;
    s = s + extra;
    if (full) { F(PR) = press; for (int k = 0; k < 6; k++) p.c[S0 + k][i] = s.a[k]; }
        atomicAdd((Pair*)&amount[team], (Pair)(long long)(clampf(press / g.stiff[f], -4, 4) * F(VOL) * J1 * cell * 1.1e9f)); atomicAdd((Pair*)&total[team], (Pair)(long long)(F(VOL) * J1 * cell * 1.6e7f));
    }
    __syncthreads(); float3 mv = make_float3(0, 0, 0); float m = 0, room = 0;
    if (on) {
        const float mean = total[team] > 0 ? (float)amount[team] / (float)total[team] * (1.6e7f / 1.1e9f) : press / g.stiff[f]; press = mean * g.stiff[f];
        // the momentum matrix for the next scatter takes the place of the velocity gradient; it holds the mean pressure
        const float vol = F(VOL), h = dt * vol * J1, a = h * ax.m, b = h * ay.m, c = h * az.m; m = vol * MT[info & 255].rho; room = vol * J1; mv = m * v;
        c0 = make_float3(m * c0.x - a * (s.a[0] - press), m * c0.y - a * s.a[3], m * c0.z - a * s.a[4]); c1 = make_float3(m * c1.x - b * s.a[3], m * c1.y - b * (s.a[1] - press), m * c1.z - b * s.a[5]);
        c2 = make_float3(m * c2.x - c * s.a[4], m * c2.y - c * s.a[5], m * c2.z - c * (s.a[2] - press));
        if (!GO) { F(C0) = c0.x; F(C1) = c0.y; F(C2) = c0.z; F(C3) = c1.x; F(C4) = c1.y; F(C5) = c1.z; F(C6) = c2.x; F(C7) = c2.y; F(C8) = c2.z; }
        if (lead) { const float share = fminf((float)total[team], 6.4e7f) * .0625f; atomicAdd((Pair*)&pnext[node(g, f, ax.e, ay.e, az.e)], pair(clampf(mean, -4, 4) * .25f * share, share)); }        // the first of each group passes its pressure on, for contact
    }
    if (gone) { atomicAdd((Pair*)&watch[2], (Pair)1); atomicAdd((Pair*)&watch[4], (Pair)(long long)(F(W_) * 1.07374e9f)); }
    if (!GO) { // the watch: energy used up so far, moving energy and top speed. Added up in the pass before each look, so it costs next to nothing
        // the sums are used again, but only once everybody has read the mean pressure from them
        __syncthreads(); amount[threadIdx.x] = total[threadIdx.x] = 0; __shared__ unsigned top; if (threadIdx.x == 0) top = 0; __syncthreads();
        if (on) { const float s2 = dot(v, v); atomicAdd((Pair*)&amount[warp], (Pair)(long long)rintf(F(W_) * 1.07374e9f)); atomicAdd((Pair*)&total[warp], (Pair)(long long)(.5f * m * s2 * 1.07374e9f)); const unsigned u = __float_as_uint(s2); if (u > top) atomicMax(&top, u); }
        __syncthreads(); if (threadIdx.x < 8) { atomicAdd((Pair*)&watch[0], (Pair)amount[threadIdx.x]); atomicAdd((Pair*)&watch[1], (Pair)total[threadIdx.x]); } if (threadIdx.x == 8) atomicMax((unsigned*)&watch[3], top);
    }
    if (GO) { if (!on) { ax = axis(g.px[4], g.kx, g.px, g.lx, g.inv); ay = axis(g.py[4], g.ky, g.py, g.ly, g.inv); az = axis(g.pz[4], g.kz, g.pz, g.lz, g.inv); } scatter(on, f, ax, ay, az, m, room, mv, c0, c1, c2, g, out, gm); }
}

// ------------------------------------------------------------------ recording and measuring
struct Pack { float ext[3], vtop; };
__global__ void k_pack(int n, Part p, const int* where, const int* ids, Pack k, unsigned short* out) {
    ID; const int t = i; { const int i = where[ids[t]]; unsigned short* o = out + 6 * t; unsigned char* b = (unsigned char*)(o + 3);
      auto u = [](float x) { return (unsigned short)(clampf(x, 0, 1) * 65534); }; auto c = [](float x) { return (unsigned char)clampf(x * 255, 0, 255); };
      o[0] = INF(i) & IDLE ? 65535 : u(F(X) / k.ext[0]); o[1] = u(F(Y) / k.ext[1]); o[2] = u(F(Z) / k.ext[2]);
      const bool idle = INF(i) & IDLE; Sym s; for (int q = 0; q < 6; q++) s.a[q] = idle ? 0 : p.c[S0 + q][i]; const float pr = idle ? 0 : F(PR); /* nobody keeps the stress of what is out of play */ s.a[0] -= pr; s.a[1] -= pr; s.a[2] -= pr; const float mean = tr(s) / 3;
      b[0] = c(sqrtf(F(VX) * F(VX) + F(VY) * F(VY) + F(VZ) * F(VZ)) / k.vtop * (200.f / 255)); b[1] = c(sqrtf(mises(devi(s)) / 2.5f)); b[2] = c(sqrtf(fmaxf(F(EP), 0) / 3));
      b[3] = c((F(T_) - 293) / 1200); b[4] = c(F(D_)); b[5] = c((mean / 2 * 127 + 127) / 255); }
}
__global__ void k_xray(int n, int off, Part p, int nm, int w, int h, float x0, float px, int mirror, float xs, int hf, float* img) {
    IDF; const unsigned f = INF(i); if (f & IDLE) return; const int m = hf && (int)((f >> 8) & 255) == hf ? 3 : 1; const float q = F(VOL) * MT[f & 255].rho / (px * px) * .1f / (m * m), l = cbrtf(F(VOL)) / 3;     // mg/mm2 -> g/cm2; the head's larger particles are spread over 3x3 points
    for (int side = 0; side <= mirror; side++) for (int e = 0; e < m * m; e++) {
        const float xx = (side ? xs - F(X) : F(X) - xs) + (e / m - m / 2) * l, u = (xx - x0) / px - .5f, v = (F(Z) + (e % m - m / 2) * l) / px - .5f; const int iu = (int)floorf(u), iv = (int)floorf(v); const float fu = u - iu, fv = v - iv;
        if (iu < 0 || iv < 0 || iu > w - 2 || iv > h - 2) continue;
        float* o = img + (size_t)(f & 255) * w * h + (size_t)iu * h + iv; atomicAdd(o, q * (1 - fu) * (1 - fv)); atomicAdd(o + h, q * fu * (1 - fv)); atomicAdd(o + 1, q * (1 - fu) * fv); atomicAdd(o + h + 1, q * fu * fv);
    }
}
__global__ void k_squash(int n, const float* a, float k, unsigned short* o) { ID; o[i] = (unsigned short)(sqrtf(clampf(a[i] * k, 0, 1)) * 65535); }
// kinetic energy of bullets, armour and head, then dissipated work of each. Added up within a warp and a block first: millions of threads waiting for the same six numbers take longer than the physics
__global__ void k_sums(int n, int off, Part p, int hf, double* out) {
    const int t = off + blockIdx.x * blockDim.x + threadIdx.x, i = min(t, n - 1); double a[6] = {0, 0, 0, 0, 0, 0};
    if (t < n) { const unsigned q = INF(i); const int v = (q >> 8) & 255, f = !v ? 0 : v == hf ? 2 : 1; a[3 + f] = F(W_); if (!(q & IDLE)) a[f] = .5f * F(VOL) * MT[q & 255].rho * (F(VX) * F(VX) + F(VY) * F(VY) + F(VZ) * F(VZ)); }
    __shared__ double part[8][6]; const int warp = threadIdx.x >> 5, lane = threadIdx.x & 31;
    for (int k = 0; k < 6; k++) { for (int o = 16; o; o >>= 1) a[k] += __shfl_down_sync(0xffffffffu, a[k], o); if (lane == 0) part[warp][k] = a[k]; }
    __syncthreads(); if (threadIdx.x < 6) { double s = 0; for (int w = 0; w < 8; w++) s += part[w][threadIdx.x]; if (s != 0) atomicAdd(out + threadIdx.x, s); }
}
__global__ void k_take(int n, const float* col, const int* where, const int* ids, float* out) { ID; out[i] = col[where ? where[ids ? ids[i] : i] : i]; }
__global__ void k_fire(int n, Part p, int a, int b) { ID; const int k = ((int*)p.c[PID])[i]; if (k >= a && k < b) { INF(i) &= ~WAIT; F(PR) = 0; for (int q = 0; q < 6; q++) p.c[S0 + q][i] = 0; } }
__global__ void k_settle(int n, Part p, float z0, float z1, int hf) { ID; const unsigned q = INF(i); if (q & IDLE) return; F(VX) = F(VY) = F(VZ) = 0; if (hf && ((q >> 8) & 255) == hf) return; if (F(Z) < z0 || F(Z) > z1) INF(i) = q | DEAD; }

// ------------------------------------------------------------------ interface for Rust
#define API extern "C" int
static thread_local char msg[256] = "";
static bool bad(cudaError_t e) { if (e == cudaSuccess) return false; snprintf(msg, sizeof msg, "%s", cudaGetErrorString(e)); return true; }
#define TRY(x) do { if (bad(x)) return 1; } while (0)
#define RUN(k, count, ...) do { const int n_ = (int)(count); if (n_ > 0) { k<<<(n_ + 255) / 256, 256>>>(n_, __VA_ARGS__); TRY(cudaGetLastError()); } } while (0)

#define RUNF(k, from, to, ...) do { const int o_ = (int)(from), n_ = (int)(to); if (n_ > o_) { k<<<(n_ - o_ + 255) / 256, 256>>>(n_, o_, __VA_ARGS__); TRY(cudaGetLastError()); } } while (0)
static size_t held = 0, most = 0; // graphics memory taken for data: now, and at most
struct Buf { void* p = nullptr; size_t cap = 0;
    int need(size_t b, double slack = 1) { if (b <= cap) return 0; if (p) cudaFree(p); p = nullptr; held -= cap; cap = 0; b = (size_t)(b * slack); if (bad(cudaMalloc(&p, b))) return 1; cap = b; held += b; if (held > most) most = held; return 0; }
    ~Buf() { if (p) cudaFree(p); held -= cap; } };

static const int Rare[] = {A10, A11, A12, A20, A21, A22, FE0, FE1, OP, AUX};
static bool rare(int c) { for (int r : Rare) if (c == r) return true; return false; }
static bool fresh(int c) { return c == PR || (c >= S0 && c <= S5); }      // stress is stored anew before anything reads it
static int gather(int from, int to, const unsigned* ord, const Some& a, const Some& b, int m) {
    switch (m) { case 0: break; case 1: RUNF(k_gather<1>, from, to, ord, a, b); break; case 2: RUNF(k_gather<2>, from, to, ord, a, b); break; case 3: RUNF(k_gather<3>, from, to, ord, a, b); break; case 4: RUNF(k_gather<4>, from, to, ord, a, b); break;
        case 5: RUNF(k_gather<5>, from, to, ord, a, b); break; case 6: RUNF(k_gather<6>, from, to, ord, a, b); break; case 7: RUNF(k_gather<7>, from, to, ord, a, b); break; default: RUNF(k_gather<8>, from, to, ord, a, b); } return 0;
}
struct Solver {
    int odd[16]{};      // fields that use the rare columns
    int span = 0; bool ready[16]{};      // nodes in one grid; which fields have scattered already
    int rate[16], ps[16], pe[16], bs[17]; bool laid = false, asleep = true;      // fields: steps per update, first particle and the one after the last, first block. laid: particles are in order, all of them. asleep: nothing has come near the head yet
    bool drawn = false;      // whether `still` holds the picture of the sleeping head
    bool soft = false; int n = 0, live = 0, na = 0, nc = 0, nm = 0, nbond = 0; float dt = 0; Grid g{}; Part p{};
    Buf watch, cols, spare, key, key2, ord, ord2, where, flag, slot, list, cf, cslot, clist, tmp, gridf, gridi, gv, gm, pc, gb, gl, gs, bi, bs_, bp, ids, pack, img, still, tiny, sq; int nids = 0;
    float* scratch[AT_ONCE]{}; unsigned* label = nullptr;       // label: which cell each particle was in when sorted
};
extern "C" const char* bl_error() { return msg; }
extern "C" size_t bl_held() { return most; }
API bl_device(char* name, int cap, size_t* free_, size_t* total) { cudaDeviceProp d; TRY(cudaGetDeviceProperties(&d, 0)); snprintf(name, cap, "%s", d.name); TRY(cudaMemGetInfo(free_, total)); return 0; }
extern "C" Solver* bl_new() { return new Solver; }
extern "C" void bl_free(Solver* s) { cudaDeviceSynchronize(); delete s; }
API bl_sync() { TRY(cudaDeviceSynchronize()); return 0; }

API bl_mats(Solver* s, const Mat* m, int n) { s->nm = n; TRY(cudaMemcpyToSymbol(MT, m, n * sizeof(Mat))); return 0; }
// particles in pid order, NCOL columns of n values
API bl_particles(Solver* s, int n, const float* const* cols, float dt) {
    if (s->watch.need(64)) return 1; TRY(cudaMemset(s->watch.p, 0, 64)); s->n = s->live = n; s->laid = s->drawn = false; s->dt = dt; const size_t st = ((size_t)n * 4 + 255) & ~(size_t)255;
    if (s->cols.need(st * NCOL, 1) || s->spare.need(st * AT_ONCE, 1) || s->key.need(st) || s->key2.need(st) || s->ord.need(st) || s->ord2.need(st) || s->where.need(st)) return 1;
    for (int k = 0; k < NCOL; k++) { s->p.c[k] = (float*)((char*)s->cols.p + st * k); if (cols[k]) TRY(cudaMemcpy(s->p.c[k], cols[k], (size_t)n * 4, cudaMemcpyHostToDevice)); else TRY(cudaMemset(s->p.c[k], 0, (size_t)n * 4)); }
    for (int k = 0; k < AT_ONCE; k++) s->scratch[k] = (float*)((char*)s->spare.p + st * k); { if (s->tiny.need(512)) return 1; int* t = (int*)s->tiny.p; TRY(cudaMemset(t, 0, 64)); RUN(k_rare, n, s->p, t); TRY(cudaMemcpy(s->odd, t, 64, cudaMemcpyDeviceToHost)); } RUN(k_where, n, (int*)s->p.c[PID], (int*)s->where.p); return 0;
}
struct GridIn { int nx, ny, nz, nf; float dx, inv; int sx, sy; float mu; int clamp; float cz1; int hf; const float* k[3]; const int* lut[3]; int nlut[3]; const int* mask; const int* grp; const float *fill, *rho, *bulk, *unit, *stiff; };
API bl_grid(Solver* s, const GridIn* a) {
    Grid& g = s->g; g.nx = a->nx; g.ny = a->ny; g.nz = a->nz; g.nf = a->nf; g.bx = g.nx / 4; g.by = g.ny / 4; g.bz = g.nz / 4; g.nb3 = g.bx * g.by * g.bz; g.dx = a->dx; g.inv = a->inv; g.sx = a->sx; g.sy = a->sy; g.mu = a->mu; g.clamp = a->clamp; g.cz1 = a->cz1; g.hf = a->hf; g.ng = 0; g.damp = 0;
    for (int f = 0; f < g.nf; f++) { g.grp[f] = a->grp[f]; if (f != g.hf && g.grp[f] > g.ng) g.ng = g.grp[f]; g.fill[f] = a->fill[f]; g.rho[f] = a->rho[f]; g.unit[f] = a->unit[f]; g.stiff[f] = a->stiff[f]; g.bulk[f] = a->bulk[f]; }
    const int nn[3] = {g.nx, g.ny, g.nz}; std::vector<float> h; std::vector<int> t; size_t of[9]; size_t ot[4];
    for (int d = 0; d < 3; d++) {
        const float* K = a->k[d]; const int n = nn[d]; of[d * 3] = h.size(); h.insert(h.end(), K, K + n + 1); of[d * 3 + 1] = h.size(); for (int i = 0; i < n; i++) h.push_back((K[i + 1] + K[i]) / 2);
        of[d * 3 + 2] = h.size(); std::vector<float> w(n); for (int i = 1; i < n - 1; i++) w[i] = (K[i + 2] - K[i - 1]) / 3; w[0] = w[1]; w[n - 1] = w[n - 2]; h.insert(h.end(), w.begin(), w.end());
        ot[d] = t.size(); t.insert(t.end(), a->lut[d], a->lut[d] + a->nlut[d]);
    }
    ot[3] = t.size(); t.insert(t.end(), a->mask, a->mask + (size_t)g.nx * g.ny);
    if (s->gridf.need(h.size() * 4) || s->gridi.need(t.size() * 4)) return 1;
    TRY(cudaMemcpy(s->gridf.p, h.data(), h.size() * 4, cudaMemcpyHostToDevice)); TRY(cudaMemcpy(s->gridi.p, t.data(), t.size() * 4, cudaMemcpyHostToDevice));
    float* f = (float*)s->gridf.p; int* q = (int*)s->gridi.p; g.kx = f + of[0]; g.px = f + of[1]; g.wx = f + of[2]; g.ky = f + of[3]; g.py = f + of[4]; g.wy = f + of[5]; g.kz = f + of[6]; g.pz = f + of[7]; g.wz = f + of[8]; g.lx = q + ot[0]; g.ly = q + ot[1]; g.lz = q + ot[2]; g.mask = q + ot[3];
    const size_t nb = (size_t)g.nb3 * g.nf * 4; if (s->flag.need(nb) || s->slot.need(nb) || s->list.need(nb + 4) || s->cf.need((size_t)g.nb3 * 4) || s->cslot.need((size_t)g.nb3 * 4) || s->clist.need((size_t)g.nb3 * 4 + 4) || s->tiny.need(512)) return 1;
    g.slot = (int*)s->slot.p; s->na = 0; return 0;
}
API bl_bonds(Solver* s, int n, const int* idx, const float* str, const int* pair) {
    s->nbond = n; if (!n) return 0; if (s->bi.need((size_t)n * 4) || s->bs_.need((size_t)n * 4) || s->bp.need((size_t)n * 4)) return 1;
    TRY(cudaMemcpy(s->bi.p, idx, (size_t)n * 4, cudaMemcpyHostToDevice)); TRY(cudaMemcpy(s->bs_.p, str, (size_t)n * 4, cudaMemcpyHostToDevice)); TRY(cudaMemcpy(s->bp.p, pair, (size_t)n * 4, cudaMemcpyHostToDevice)); return 0;
}
API bl_bond_strength(Solver* s, float* out) { if (s->nbond) TRY(cudaMemcpy(out, s->bs_.p, (size_t)s->nbond * 4, cudaMemcpyDeviceToHost)); return 0; }
API bl_press(Solver* s) { RUN(k_press, s->n, s->p, s->g); return 0; }
API bl_affine(Solver* s) { RUN(k_affine, s->n, s->p, s->g); return 0; }
// the shortest time step, and how many of them make one step of each field
API bl_dt(Solver* s, float dt, const int* rate, int nf) { s->dt = dt; for (int f = 0; f < 16; f++) { s->rate[f] = f < nf ? rate[f] : 1; s->g.dt[f] = dt * s->rate[f]; } return 0; }
API bl_awake(Solver* s) { s->asleep = false; return 0; }
// slows everything down by this share per microsecond
API bl_damp(Solver* s, float d) { s->g.damp = d; return 0; }

// list the blocks that hold material and sort particles by cell; returns the top speed
struct Watch { long long work, moving, lost; float top; };
// reads the watch and starts the next look; lost particles go on adding up
API bl_watch(Solver* s, Watch* o) { long long w[4]; TRY(cudaMemcpy(w, s->watch.p, 32, cudaMemcpyDeviceToHost)); long long left; TRY(cudaMemcpy(&left, (long long*)s->watch.p + 4, 8, cudaMemcpyDeviceToHost)); o->work = w[0] + left; o->moving = w[1]; o->lost = w[2]; const unsigned u = (unsigned)w[3]; float f; memcpy(&f, &u, 4); o->top = sqrtf(f); w[1] = w[3] = 0; TRY(cudaMemcpy(s->watch.p, w, 32, cudaMemcpyHostToDevice)); return 0; }
#ifdef PROF
#include <chrono>
static double lap_[8]; static int laps; static std::chrono::steady_clock::time_point lap0;
#define LAP(k) do { cudaDeviceSynchronize(); auto t_ = std::chrono::steady_clock::now(); if (k >= 0) lap_[k] += std::chrono::duration<double>(t_ - lap0).count() * 1e3; lap0 = t_; } while (0)
struct Told { ~Told() { if (laps) printf("per sort, ms: blocks %.2f  key %.2f  radix %.2f  columns %.2f  places %.2f | every call: clear and rest %.2f (%d sorts)\n", lap_[0] / laps, lap_[1] / laps, lap_[2] / laps, lap_[3] / laps, lap_[4] / laps, lap_[5] / laps, laps); } } told_;
#else
#define LAP(k)
#endif
API bl_rebin(Solver* s, int order, float reach, float* vmax, int* active) {
    const Grid& g = s->g; const int n = s->n, nb = g.nb3 * g.nf; int* tiny = (int*)s->tiny.p; LAP(-1); TRY(cudaMemset(tiny, 0, 64)); TRY(cudaMemset(s->flag.p, 0, (size_t)nb * 4));
#ifdef CHECK_ROOM
    if (s->na) { RUN(k_lost, n, s->p, g, tiny + 2); int k; TRY(cudaMemcpy(&k, tiny + 2, 4, cudaMemcpyDeviceToHost)); if (k) printf("lost %d\n", k); }
#endif
    RUN(k_mark, n, s->p, g, reach, (int*)s->flag.p, (float*)tiny);
    size_t b1 = 0, b2 = 0; cub::DeviceScan::ExclusiveSum(nullptr, b1, (int*)s->flag.p, (int*)s->slot.p, nb); 
    { cub::DoubleBuffer<unsigned> k((unsigned*)s->key.p, (unsigned*)s->key2.p), v((unsigned*)s->ord.p, (unsigned*)s->ord2.p); cub::DeviceRadixSort::SortPairs(nullptr, b2, k, v, n, 0, 32); }
    if (s->tmp.need(b1 > b2 ? b1 : b2, 1.2)) return 1;
    TRY(cub::DeviceScan::ExclusiveSum(s->tmp.p, b1, (int*)s->flag.p, (int*)s->slot.p, nb)); int last[2]; TRY(cudaMemcpy(last, (int*)s->slot.p + nb - 1, 4, cudaMemcpyDeviceToHost)); TRY(cudaMemcpy(last + 1, (int*)s->flag.p + nb - 1, 4, cudaMemcpyDeviceToHost));
    s->na = last[0] + last[1]; RUN(k_first, g.nf, (int*)s->slot.p, g.nb3, tiny + 20); TRY(cudaMemcpy(s->bs, tiny + 20, g.nf * 4, cudaMemcpyDeviceToHost)); s->bs[g.nf] = s->na; RUN(k_slots, nb, (int*)s->flag.p, (int*)s->slot.p, (int*)s->list.p);
    RUN(k_cflag, g.nb3, g, (int*)s->cf.p); TRY(cub::DeviceScan::ExclusiveSum(s->tmp.p, b1, (int*)s->cf.p, (int*)s->cslot.p, g.nb3)); TRY(cudaMemcpy(last, (int*)s->cslot.p + g.nb3 - 1, 4, cudaMemcpyDeviceToHost)); TRY(cudaMemcpy(last + 1, (int*)s->cf.p + g.nb3 - 1, 4, cudaMemcpyDeviceToHost)); s->nc = last[0] + last[1];
    RUN(k_slots, g.nb3, (int*)s->cf.p, (int*)s->cslot.p, (int*)s->clist.p);
    if (g.hf && s->asleep && s->nc) { int k; TRY(cudaMemset(tiny + 60, 0, 4)); RUN(k_touch, s->nc, g, (int*)s->clist.p + 1, tiny + 60); TRY(cudaMemcpy(&k, tiny + 60, 4, cudaMemcpyDeviceToHost)); if (k || getenv("BL_AWAKE")) { s->asleep = false; s->laid = false; } }
    LAP(0);
    // putting the particles themselves in order moves all their data, so that is done only every few calls: far from the impact hardly any change cells
    if (order || !s->live || !s->laid) {
        const unsigned top = (unsigned)(s->na + 1) << 6; int bits = 7; while (bits < 32 && (top >> bits)) bits++;
        // a sleeping head stays where it is, behind everything else
        const bool part = g.hf && s->asleep && s->laid; const int n = part ? s->ps[g.hf] : s->n;
        RUN(k_key, n, s->p, g, top, (unsigned*)s->key.p, (unsigned*)s->ord.p);
        LAP(1); cub::DoubleBuffer<unsigned> k((unsigned*)s->key.p, (unsigned*)s->key2.p), v((unsigned*)s->ord.p, (unsigned*)s->ord2.p); TRY(cub::DeviceRadixSort::SortPairs(s->tmp.p, b2, k, v, n, 0, bits));
        LAP(2); const unsigned* ord = v.Current(); unsigned first[17]; int start[17]; for (int f = 0; f < g.nf; f++) first[f] = (unsigned)(s->bs[f] + 1) << 6; first[g.nf] = top;
        TRY(cudaMemcpy(tiny + 64, first, (g.nf + 1) * 4, cudaMemcpyHostToDevice)); RUN(k_starts, g.nf + 1, k.Current(), n, (unsigned*)tiny + 64, tiny + 40); TRY(cudaMemcpy(start, tiny + 40, (g.nf + 1) * 4, cudaMemcpyDeviceToHost));
        for (int f = 0; f < g.nf; f++) { if (part && f == g.hf) break; s->ps[f] = start[f]; s->pe[f] = start[f + 1]; } const int at = start[g.nf]; if (!part) s->live = at;
        {
            // ranges that need the rare columns; what is out of play lies behind the rest and may come from any field
            int from[17], to[17], nr = 0; size_t want = 0; for (int f = 0; f < g.nf; f++) if (s->odd[f] && start[f + 1] > start[f] && !(part && f == g.hf)) { if (nr && to[nr - 1] == s->ps[f]) to[nr - 1] = s->pe[f]; else { from[nr] = s->ps[f]; to[nr++] = s->pe[f]; } want += start[f + 1] - start[f]; }
            if (nr && at < n) { if (to[nr - 1] == at) to[nr - 1] = n; else { from[nr] = at; to[nr++] = n; } want += n - at; }
            const bool whole = !part && want * 2 > (size_t)n;      // moving back costs as much again, so a large share is moved for all
            Some a, b; int id[AT_ONCE], m = 0;
            auto flush = [&](bool some) -> int {
                if (!m) return 0;
                if (!some) { if (gather(0, n, ord, a, b, m)) return 1; for (int k = 0; k < m; k++) { if (part) TRY(cudaMemcpy(a.c[k], b.c[k], (size_t)n * 4, cudaMemcpyDeviceToDevice)); else { s->p.c[id[k]] = b.c[k]; s->scratch[k] = a.c[k]; } } }
                else { for (int r = 0; r < nr; r++) if (gather(from[r], to[r], ord, a, b, m)) return 1; for (int r = 0; r < nr; r++) for (int k = 0; k < m; k++) TRY(cudaMemcpy(a.c[k] + from[r], b.c[k] + from[r], (size_t)(to[r] - from[r]) * 4, cudaMemcpyDeviceToDevice)); }
                m = 0; return 0; };
            for (int pass = 0; pass < 2; pass++) { for (int c = 0; c < NCOL; c++) { if (fresh(c)) continue; if ((rare(c) && !whole) != (pass == 1)) continue; if (pass == 1 && !nr) continue; id[m] = c; a.c[m] = s->p.c[c]; b.c[m] = s->scratch[m]; if (++m == AT_ONCE && flush(pass == 1)) return 1; } if (flush(pass == 1)) return 1; }
        }
        LAP(3); RUN(k_where, n, (int*)s->p.c[PID], (int*)s->where.p);
        s->laid = true; s->label = k.Current(); LAP(4);
#ifdef PROF
        laps++;
#endif
    }
    TRY(cudaMemcpy(vmax, tiny, 4, cudaMemcpyDeviceToHost)); *active = s->na;
    const size_t m = (size_t)(s->na + 1) * 64; if (s->gv.need(m * 32, 1.25) || s->gm.need(m * 4, 1.25) || s->pc.need(m * 8, 1.25)) return 1;
    TRY(cudaMemset(s->gv.p, 0, m * 32)); s->span = (int)m; for (int f = 0; f < g.nf; f++) { s->g.at[f] = 0; s->ready[f] = false; } TRY(cudaMemset(s->gm.p, 0, m * 4)); TRY(cudaMemset(s->pc.p, 0, m * 8));
    if (s->nbond && s->nc) { const size_t q = (size_t)s->nc * 64 * 3 * 4; if (s->gb.need(q, 1.5) || s->gl.need(q, 1.5)) return 1; }
    const int upto = g.hf && s->asleep && s->laid ? s->ps[g.hf] : s->live;       // without a sleeping head
    s->soft = false; for (int f = 0; f < g.nf; f++) if (g.fill[f] > 1) s->soft = true;
    if (s->soft && s->nc) { const size_t q = (size_t)s->nc * 64; if (s->gs.need(q * 4, 1.5)) return 1; TRY(cudaMemset(s->gs.p, 0, q * 4)); RUN(k_tough, upto, s->p, g, (int*)s->cslot.p, (float*)s->gs.p); }
    LAP(5); return 0;
}


enum Stage { CLEAR, P2G, FOLD, NORMALIZE, BONDS, CONTACT, EDGES, UNFOLD, BREAK, UPDATE };
// Fields with longer steps take part in the first and the last of the short steps that make up one of theirs. In between their grid velocities stay as they are,
// and contact with other fields goes on changing them, so momentum passes exactly.
API bl_stage(Solver* s, int stage, int full, int phase) {
    const Grid& g = s->g; const int nc = s->nc; float4* gv = (float4*)s->gv.p; float2* pc = (float2*)s->pc.p; float *gm = (float*)s->gm.p, *gb = (float*)s->gb.p, *gl = (float*)s->gl.p; const int* list = (int*)s->list.p;
    const int n1 = g.ny * g.nz, n2 = g.nx * g.nz; auto due = [&](int f) { return !(g.hf && f == g.hf && s->asleep) && phase % s->rate[f] == 0; }; auto done = [&](int f) { return !(g.hf && f == g.hf && s->asleep) && (phase + 1) % s->rate[f] == 0; };
    auto each = [&](auto on, auto go) { // neighbouring fields that take part are done in one go
        for (int a = 0; a < g.nf;) { if (!on(a)) { a++; continue; } int b = a + 1; while (b < g.nf && on(b) && s->pe[b - 1] == s->ps[b] && g.at[b] == g.at[a]) b++; if (go(a, b, gv + g.at[a])) return 1; a = b; } return 0; };
#define PART(k, ...) RUNF(k, s->ps[a], s->pe[b - 1], __VA_ARGS__)
#define NODE(k, ...) RUNF(k, s->bs[a] * 64, s->bs[b] * 64, __VA_ARGS__)
    auto any = [](int) { return true; }; auto fresh = [&](int f) { return due(f) && !s->ready[f]; };
    switch (stage) {
        case CLEAR: return each(fresh, [&](int a, int b, float4* v) { NODE(k_clear, v, gm); return 0; });
        case P2G: return each(fresh, [&](int a, int b, float4* v) { PART(k_p2g, s->p, g, v, gm); return 0; });
        case FOLD: return each(due, [&](int a, int b, float4* v) { if (g.sx >= 0) RUNF(k_fold, a * n1, b * n1, g, 0, 0, v, gm); if (g.sy >= 0) RUNF(k_fold, a * n2, b * n2, g, 1, 0, v, gm); return 0; });
        case UNFOLD: return each(any, [&](int a, int b, float4* v) { if (g.sx >= 0) RUNF(k_fold, a * n1, b * n1, g, 0, 1, v, gm); if (g.sy >= 0) RUNF(k_fold, a * n2, b * n2, g, 1, 1, v, gm); return 0; });
        case NORMALIZE: if (each(due, [&](int a, int b, float4* v) { NODE(k_normalize, g, list, v, gm, pc); if (g.sx >= 0) RUNF(k_twin, a * n1, b * n1, g, 0, gm); if (g.sy >= 0) RUNF(k_twin, a * n2, b * n2, g, 1, gm); return 0; })) return 1;
            for (int f = 0; f < g.nf; f++) if (due(f)) s->ready[f] = false; break;
        case BONDS: if (s->nbond && nc) { RUN(k_zero, 192 * nc, gb); RUN(k_zero, 192 * nc, gl); RUN(k_bond_p2g, s->nbond, s->p, g, (int*)s->where.p, (int*)s->bi.p, (float*)s->bs_.p, (int*)s->bp.p, (int*)s->cslot.p, nc, gb); } break;
        case CONTACT: RUN(k_contact, nc * 64, g, s->dt, (int*)s->clist.p + 1, gv, gm, s->nbond > 0, gb, gl, nc, s->soft ? (float*)s->gs.p : nullptr); break;
        case EDGES: if (g.clamp) return each(any, [&](int a, int b, float4* v) { NODE(k_edges, g, list, v); return 0; }); break;
        case BREAK: if (s->nbond && nc) RUN(k_bond_break, s->nbond, s->p, g, (int*)s->where.p, (int*)s->bi.p, (float*)s->bs_.p, (int*)s->bp.p, (int*)s->cslot.p, nc, gl); break;
        case UPDATE: { static const bool apart = getenv("BL_APART") != nullptr; const bool go = !full && !apart; if (full) TRY(cudaMemsetAsync(s->watch.p, 0, 16));
            if (each(done, [&](int a, int b, float4* v) { float4* o = gv + (g.at[a] ? 0 : s->span); if (go) { NODE(k_clear, o, gm); PART(k_update<true>, s->p, g, s->label, v, pc, 0, o, gm, (long long*)s->watch.p); } else PART(k_update<false>, s->p, g, s->label, v, pc, full, nullptr, nullptr, (long long*)s->watch.p); return 0; })) return 1;
            if (go) for (int f = 0; f < g.nf; f++) if (done(f)) { s->ready[f] = true; s->g.at[f] = g.at[f] ? 0 : s->span; } } break;
    }
    return 0;
}
API bl_fire(Solver* s, int a, int b) { s->laid = false; RUN(k_fire, s->n, s->p, a, b); return 0; }
API bl_settle(Solver* s, float z0, float z1) { RUN(k_settle, s->n, s->p, z0, z1, s->g.hf); return 0; }
// A sleeping head has not moved and has used up no energy, and it lies in one piece: `a` up to `b`. Measuring can leave it out.
static bool rests(const Solver* s, int& a, int& b) { const int f = s->g.hf; if (!f || !s->asleep || !s->laid) { a = b = s->n; return false; } a = s->ps[f]; b = s->pe[f]; return true; }
API bl_sums(Solver* s, double* out) { int a, b; rests(s, a, b); TRY(cudaMemset(s->tiny.p, 0, 64)); RUNF(k_sums, 0, a, s->p, s->g.hf, (double*)s->tiny.p); RUNF(k_sums, b, s->n, s->p, s->g.hf, (double*)s->tiny.p); TRY(cudaMemcpy(out, s->tiny.p, 48, cudaMemcpyDeviceToHost)); return 0; }
// one column for chosen particles (ids on the host), or for all of them in pid order when ids is null
API bl_take(Solver* s, int col, const int* ids, int n, float* out) {
    if (s->pack.need((size_t)n * 12)) return 1; const int* d = nullptr;
    if (ids) { if (s->sq.need((size_t)n * 4)) return 1; TRY(cudaMemcpy(s->sq.p, ids, (size_t)n * 4, cudaMemcpyHostToDevice)); d = (int*)s->sq.p; }
    RUN(k_take, n, s->p.c[col], (int*)s->where.p, d, (float*)s->pack.p); TRY(cudaMemcpy(out, s->pack.p, (size_t)n * 4, cudaMemcpyDeviceToHost)); return 0;
}
API bl_record(Solver* s, const int* ids, int n, int images) { s->nids = n; s->drawn = false; if (s->ids.need((size_t)n * 4) || s->pack.need((size_t)n * 12) || s->img.need((size_t)images * 4) || s->sq.need((size_t)images * 2)) return 1; TRY(cudaMemcpy(s->ids.p, ids, (size_t)n * 4, cudaMemcpyHostToDevice)); return 0; }
// packs a frame on the card and starts copying it; `ev` tells when it has arrived
API bl_frame(Solver* s, const Pack* k, unsigned short* out, int nm, int w, int h, float x0, float px, int mirror, float xs, float scale, unsigned short* xray, void** ev) {
    const int ni = nm * w * h; if (s->pack.need((size_t)s->nids * 12) || s->sq.need((size_t)ni * 2)) return 1;
    RUN(k_pack, s->nids, s->p, (int*)s->where.p, (int*)s->ids.p, *k, (unsigned short*)s->pack.p); TRY(cudaMemcpyAsync(out, s->pack.p, (size_t)s->nids * 12, cudaMemcpyDeviceToHost));
    int a, b; const size_t size = (size_t)ni * 4; if (rests(s, a, b)) {     // the head's picture stays the same while it sleeps
        if (!s->drawn) { if (s->still.need(size)) return 1; TRY(cudaMemsetAsync(s->still.p, 0, size)); RUNF(k_xray, a, b, s->p, nm, w, h, x0, px, mirror, xs, s->g.hf, (float*)s->still.p); s->drawn = true; }
        TRY(cudaMemcpyAsync(s->img.p, s->still.p, size, cudaMemcpyDeviceToDevice));
    } else TRY(cudaMemsetAsync(s->img.p, 0, size));
    RUNF(k_xray, 0, a, s->p, nm, w, h, x0, px, mirror, xs, s->g.hf, (float*)s->img.p); RUNF(k_xray, b, s->n, s->p, nm, w, h, x0, px, mirror, xs, s->g.hf, (float*)s->img.p); RUN(k_squash, ni, (float*)s->img.p, scale, (unsigned short*)s->sq.p); TRY(cudaMemcpyAsync(xray, s->sq.p, (size_t)ni * 2, cudaMemcpyDeviceToHost));
    cudaEvent_t e; TRY(cudaEventCreate(&e)); TRY(cudaEventRecord(e)); *ev = e; return 0;
}
API bl_wait(void* ev) { cudaEvent_t e = (cudaEvent_t)ev; TRY(cudaEventSynchronize(e)); TRY(cudaEventDestroy(e)); return 0; }
extern "C" void* bl_host(size_t bytes) { void* p = nullptr; return bad(cudaHostAlloc(&p, bytes, cudaHostAllocDefault)) ? nullptr : p; }
extern "C" void bl_host_free(void* p) { cudaFreeHost(p); }
