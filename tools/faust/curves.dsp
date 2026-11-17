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

// Shared asymmetric tanh, unit slope at zero.
aclip(kk, bb, x) = (ma.tanh(kk * (x + bb)) - ma.tanh(kk * bb)) / (kk * (1.0 - ma.tanh(kk * bb) * ma.tanh(kk * bb)));

classA(x) = aclip(0.9, 0.12, x);
germanium(x) = aclip(2.2, 0.35, x);

// Asymmetric algebraic clip: each side has its own knee.
transformer(x) = x / (1.0 + 1.0 * max(x, 0.0) + 1.7 * max(-x, 0.0));

// asinh on the positive side, softer asinh on the negative side.
ash(y) = log(y + sqrt(y * y + 1.0));
diode(x) = ash(max(x, 0.0)) - ash(0.6 * max(-x, 0.0)) / 0.6;

// Soft positive knee, harder negative knee.
transistor(x) = max(x, 0.0) / sqrt(1.0 + max(x, 0.0) * max(x, 0.0))
              - max(-x, 0.0) / pow(1.0 + pow(max(-x, 0.0), 6.0), 1.0 / 6.0);

// Symmetric: odd harmonics only.
odd(x) = x / sqrt(1.0 + x * x);

// Sine fold: harmonics climb quickly with drive.
sineFold(x) = sin(1.6 * x) / 1.6;

// Symmetric hard rail with a tight knee.
rail(x) = x / pow(1.0 + pow(abs(x), 8.0), 1.0 / 8.0);

// Sharp positive knee, soft negative knee.
pentode(x) = ma.tanh(1.6 * max(x, 0.0)) / 1.6 + ma.tanh(0.9 * min(x, 0.0)) / 0.9;

// Power-stage style: cubic bend into tanh.
power(x) = ma.tanh(x + 0.1 * x * x * x);

// Hard limit with a corner at +-1.
hardClip(x) = x / max(1.0, abs(x));

// Two cascaded soft clips.
fuzzS(x) = ma.tanh(2.0 * x) / 2.0;
fuzz(x) = fuzzS(fuzzS(x));

// Arctan: gentle, slope 1 at zero.
arctan(x) = atan(1.5707963 * x) * 2.0 / 3.1415927;

// Exponential asymmetry: bounded positive side, soft negative side.
varistor(x) = (1.0 - exp(-2.0 * max(x, 0.0))) / 2.0 + (exp(min(x, 0.0)) - 1.0);

// Sine with unequal drive per side.
sineAsym(x) = sin(1.2 * max(x, 0.0)) / 1.2 + sin(0.8 * min(x, 0.0)) / 0.8;

// Cubic bend, flat beyond +-1.
cubic(x) = y - y * y * y / 3.0 with { y = min(max(x, -1.0), 1.0); };

// Quadratic bias: adds even harmonics through a tanh.
quad(x) = ma.tanh(x + 0.3 * x * x);

// Logarithmic compression with a different slope per side.
logC(x) = log(1.0 + 2.0 * max(x, 0.0)) / 2.0 - log(1.0 - 4.0 * min(x, 0.0)) / 4.0;

// Half wave: clean on the negative side, tanh on the positive side.
half(x) = min(x, 0.0) + ma.tanh(max(x, 0.0));

process = tri, dual, tube, classA, transformer, diode, transistor, germanium, odd, sineFold, rail, pentode, power, hardClip, fuzz, arctan, varistor, sineAsym, cubic, quad, logC, half;
