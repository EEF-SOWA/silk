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

Drive runs from 0 to 24 dB. Mix runs from 0 to 100 percent. The model keeps small-signal gain near unity, so Drive changes character more than level.

## Tone

Smile is a U-shaped tone control. At 100 percent it adds 4 dB at 100 Hz, cuts 3 dB at 1 kHz and adds 4 dB at 8 kHz.

Air adds up to 6 dB at 12 kHz. Use it after the high band to make the top feel open.

Output trims the result from -12 to +12 dB.

Mix blends the processed band sum with the unprocessed band sum. At 0 percent you hear the crossover path without added harmonics.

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

The crossover uses Linkwitz-Riley filters. The Mix control uses the band sum as its dry source. This avoids phase cancellation between the wet and dry paths.
