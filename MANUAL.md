# Silk manual

Silk is a three-band harmonic exciter. Put it on a track or bus. Start with the Silk Air preset and adjust the three band mixes.

## Bands

- Low covers everything below 200 Hz. It adds weight and low-order harmonics.
- Mid covers 200 Hz to 4 kHz. It adds presence and body.
- High covers everything above 4 kHz. It adds silk and air.

Each band has a Character selector, a Drive control and a Mix control.

- Tape is the softest. It uses iron hysteresis and a gentle top-end rolloff.
- Triode is even-harmonic warmth. It suits vocals, strings and pianos.
- Dual Triode is tighter and more compressed. It suits drums and dense mixes.
- Tube is odd-harmonic and forward. It suits bass, synths and rock guitars.
- Class A is a clean, even-led warmth with a gentle knee. It suits acoustic sources.
- Transformer is a steady iron-core color with a third-harmonic lean. It suits drums and buses.
- Diode is a symmetric-looking clip with little harmonic content at third. It suits fast, bright sources.
- Transistor is a soft positive side and a hard negative side. It suits guitars and vocals that need edge.
- Germanium is the strongest even-harmonic color. It suits lead vocals and vintage character. Keep Drive low; its aliasing is the highest of the set.
- Odd is symmetric, odd harmonics only. It suits bass and clean-up.
- Sine Fold is a sine wavefolder: harmonics climb quickly with Drive. It suits synths and percussion.
- Rail is a symmetric hard rail with a tight knee. It suits limiting-style thickening.
- Pentode has a sharp positive knee and a soft negative side. It suits snare and bright guitar.
- Power is a cubic bend into a soft limit. It suits bass and full mixes.
- Hard Clip is a symmetric limit with a corner at full scale. It is the most aggressive; use low Drive.
- Fuzz runs two soft clips in series. It is dense and sustains. It suits leads and distorted bass.
- Arctan is the gentlest bounded curve. It adds little color and suits mix bus glue.
- Varistor is an exponential asymmetry. It adds even harmonics with a soft ceiling. It suits vocals.
- Sine Asym is a sine fold with unequal drive per side. It suits synth pads and keys.
- Cubic is a cubic bend that goes flat past full scale. It has a smooth, rounded top. It suits keys and pads.
- Quad adds a square term before the tanh. It gives strong even harmonics with a gentle top. It suits vocals and guitars.
- Log compresses with a logarithmic curve, with a steeper negative side. It suits drums and percussion.
- Half is clean on the negative side and tanh on the positive side. It adds uneven, bright harmonics. Its aliasing is the highest of the set; use low Drive.

Drive runs from 0 to 24 dB. Mix runs from 0 to 100 percent. The model keeps small-signal gain near unity, so Drive changes character more than level.

## Tone

Smile is a U-shaped tone control. At 100 percent it adds 4 dB at 100 Hz, cuts 3 dB at 1 kHz and adds 4 dB at 8 kHz.

Air adds up to 6 dB at 12 kHz. Use it after the high band to make the top feel open.

Output trims the result from -12 to +12 dB.

Master Mix (`Mix` in the host) blends the processed band sum with the unprocessed band sum. At 0 percent you hear the crossover path without added harmonics.

Bypass sends the input through the 47-sample delay. The host sees the same latency in both states.

## Presets

- Silk Air is the default. Balanced low weight, triode mid and tape air.
- Smile Curve lifts the ends and leaves a soft middle.
- Tape Glue uses tape on all three bands. It is the softest option.
- Triode Warm uses triode on all three bands. It is the roundest option.
- Dual Drive uses dual triode on all three bands. It is the most controlled option.
- Tube Heat uses tube on all three bands. It is the most forward option.

## Limits

Silk oversamples four times. It adds 47 samples of latency and reports that value to the host.

The crossover uses Linkwitz-Riley filters. The Master Mix control uses the band sum as its dry source. This avoids phase cancellation between the wet and dry paths.
