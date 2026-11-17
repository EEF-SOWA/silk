import("stdfaust.lib");

// Static curve family for Silk. The Rust table is generated from these formulas.
k = 1.15;
b = 0.22;

triRaw(x) = (ma.tanh(k * (x + b)) - ma.tanh(k * b))
            / (k * (1.0 - ma.tanh(k * b) * ma.tanh(k * b)));

tri(x) = triRaw(x);

dualRaw(x) = triRaw(0.8 * triRaw(x) + 0.03) - triRaw(0.03);
dual(x) = dualRaw(x) / 0.78556817;

tubeRaw(x) = 0.5 * (triRaw(x + 0.15) - triRaw(-x + 0.15)) + 0.05 * triRaw(x);
tube(x) = tubeRaw(x) / 0.94359775;

process = tri, dual, tube;
