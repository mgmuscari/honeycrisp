# SCSI hard disk: which drive to model, and how it moves and sounds

Research for Honeycrisp's Apple II SCSI Card target. Research only: no code, and no other emulator's source was read.
Compiled 2026-10-24.

**Recommendation:** model the **Quantum ProDrive 40S**, the mechanism inside the **Apple Hard Disk 40SC**, and make **40 MB the default preset**.
Its 1988 OEM product manual is on bitsavers and gives nearly every number we need, including a four-point seek table, zone layout, skew, cache, spin-up time, actuator design and acoustics.
Keep the **Seagate ST225N** (the 20SC's drive, with a stepper and band actuator) as a second "voice". It sounds completely different, and its OEM manual is also on bitsavers.

How page numbers are given: "PDF p.N" is the page in the PDF file, and the printed page number follows in brackets.

Sources:

- **[QPM]** Quantum ProDrive 40S/80S Product Manual, Rev A, 6/88. https://www.bitsavers.org/pdf/quantum/ProDrive/Quantum_ProDrive_40S_80S_Product_Manual_Jun88.pdf (mirror: https://archive.org/details/bitsavers_quantumQuaroductManualJun88_6537414)
- **[SNM]** Seagate ST225N OEM Manual 36015-001G, Nov 1985. It sits in bitsavers' `ST-225N_Apple20` directory. https://www.bitsavers.org/pdf/seagate/scsi/ST-225N_Apple20/36015-001G_ST225N_OEM_Manual_198511.pdf
- **[S225]** Seagate ST225 (ST412-interface sibling) OEM Manual, Oct 1985. This manual describes the actuator and stepper; the SCSI manual does not. https://theretroweb.com/storage/documentation/seagate-st225-oem-manual-oct85-ocr-compressed-65464f4d92b67752003819.pdf
- **[APB]** Apple, *Apple External Hard Disks 20SC/40SC/80SC/160SC* brochure, Feb 1989. https://www.cvxmelody.net/Apple%20External%20Hard%20Disks%2020SC%2040SC%2080SC%20160SC%20brochure%20(Feb%201989).pdf

---

## 1. Apple's SCSI hard disks and what was inside them

According to Apple's 1989 brochure, all four models work with the Apple IIe and IIGS through the Apple II SCSI Interface Card (A2B2087) ([APB] PDF p.1–2).

| Apple model | Apple's published specs [APB] | Mechanism inside | Evidence |
|---|---|---|---|
| **20SC** (M2620) | 4 surfaces, 17 blocks/track, 41,060 blocks, 3,600 rpm, 68 ms avg seek, 20 s start and 20 s spin-down (PDF p.2) | **Seagate ST225N** at first; later a **MiniScribe 8425SA** | Wikipedia [HD20SC] gives part numbers 825-1388-A (ST225N) and 825-1339-B (MiniScribe). Bitsavers files the ST225N manual under `ST-225N_Apple20`. The fingerprint also matches: 4 heads, 17 spt and 3,600 rpm ([SNM] PDF p.12–13 [3–4]). |
| **40SC** (M2644) | "3 or 4" surfaces, "28, 33, or 35" blocks/track, "3,600 or 3,662 rpm", 82,020 blocks, 30 ms avg (PDF p.3) | **Quantum ProDrive 40S**, plus at least one other second-source drive (the "4 surfaces / 33 spt / 3,600 rpm" variant, not identified) | The 3-surface / 28-and-35-spt / 3,662-rpm variant matches the ProDrive 40S exactly: 3 heads, 3,662 rpm, 35 spt outer and 28 spt inner ([QPM] PDF p.16 [1-4], p.117 [B-1]). Owners also report a Quantum inside ([A2C] https://appletothecore.me/files/1987_apple_a0sc.php). |
| **80SC** (M2688) | 5 surfaces, 28 or 35 blocks/track, 3,662 rpm, 163,940 blocks, 20 ms avg (PDF p.4) | **Quantum ProDrive 80S** family | The spt and rpm match exactly. Apple says 5 surfaces where Quantum says 6 heads ([QPM] p.16), so Apple's sheet may count differently. Apple-labelled ProDrive 80S units circulate (e.g. https://www.worthpoint.com/worthopedia/scsi-hard-drive-quantum-prodrive-80s-102435801). |
| **160SC** (M2666) | 5 surfaces, 32–54 blocks/track (zoned), 3,600 rpm, 327,780 blocks, 18 ms (PDF p.5) | **Not established.** No primary source found. | Most likely a later Quantum, but I could not cite one. Do not claim a mechanism. |

Two other names from the brief:

- **Rodime** built the 3.5″ mechanism in the earlier **Hard Disk 20**, which used the floppy port and was not SCSI ([Rodime] https://en.wikipedia.org/wiki/Rodime).
- I found no primary evidence of Conner drives in these enclosures.

The Apple II SCSI card shipped in 1986 alongside the 20SC. ProDOS volumes are capped at 32 MB, so drives larger than that were partitioned ([A2SCSI] https://apple.fandom.com/wiki/Apple_II_SCSI_Card; [HD20SC] https://en.wikipedia.org/wiki/Hard_Disk_20SC). This matters for our 40/80/160 MB presets: a real 40SC on a IIgs carried more than one ProDOS partition.

## 2. The ProDrive 40S, from its manual

| Quantity | Value | Where in [QPM] |
|---|---|---|
| Capacity | 82,029 × 512-byte blocks (40 MiB, "42 MB") | PDF p.15 [1-3]; p.117 [B-1] |
| Geometry | 834 data cylinders, 3 heads, 2 disks, 2,502 tracks, 1,000 tpi, RLL 2,7 | p.16 [1-4] |
| **Zones** | **2 zones.** Cylinders 0–589 have 35 sectors/track; 590–833 have 28. One spare sector per 6 tracks. | p.117 [B-1]; p.89 [5-49] (spt "28 or 35") |
| Media rate | Outer zone 10 Mbit/s (1.25 MB/s), inner zone 8 Mbit/s (1.0 MB/s). Bursts up to 1.25 MB/s. | p.59 [5-19]; p.15 [1-3] |
| Rotation | 3,662 rpm ±0.3% (16.38 ms per revolution; 61.03 Hz) | p.16 [1-4] |
| Avg latency | 8.3 ms | p.15 [1-3] |
| **Seek: single track / avg / ⅓ stroke / full stroke** | **6 / 19 / 20 / 35 ms** typical. Maximum nominal is 7/21/23/40; worst case 7/23/25/45. | p.15 [1-3] |
| Seek definition | Times include head settling and exclude command overhead and latency. Averages are over 1,000 seeks. A seek error can take up to 5 s, and a full recalibration takes about 5 s. | p.15 [1-3]; p.17 [1-5] |
| Head switch | 3.0 ms | p.15 [1-3] |
| Interleave / skew | 1:1. Track skew 7 sectors, cylinder skew 15 sectors. | p.89 [5-49]; pp.117–118 [B-1, B-2] |
| Buffer / cache | 64 KB "DisCache": 4 segments of 16 KB by default, LRU. Prefetches 16 blocks max and 1 block min by default. Writes go straight through to disk. Prefetch runs only while the drive is idle. | p.13 [1-1]; pp.113–115 [A-1–A-3] |
| Command overhead | "a few hundred microseconds" for cache management. Quantum gives no single command-overhead figure. A cache hit saves "27 milliseconds on average" (19 ms seek plus 8.3 ms latency). | p.115 [A-3]; p.114 [A-2] |
| SCSI bus rate | 2.0 MB/s asynchronous, 4.0 MB/s synchronous | p.15 [1-3] |
| Spin-up | Power-up time 13 typ / 15 max / 18 worst-case seconds. The "ready" figure is 15 s. The 12 V start-current profile settles after about 4 s. | p.15 [1-3]; p.26 [2-8]; p.23 [2-5] |
| START/STOP UNIT | Stop disables both spindle and actuator. Start needs "up to 30 seconds" before disk access. **This contradicts the 15 s above.** The WS jumper makes the drive wait for START. | p.98 [5-58]; p.26 [2-8] |
| Actuator | **Rotary voice coil**: a single-phase coil between two-pole magnet plates, with **crash stops** at both ends of travel. Position comes from an **optical encoder** (an IR LED and a scale on the head stack). Wedge data on the inside and outside tracks is read at power-on to calibrate. | pp.28–30 [3-2–3-4] |
| Parking | A dedicated landing zone plus **AIRLOCK**: an air vane latches the actuator until airflow from the spinning disks swings it free. At power-off, an electronic return pulls the actuator into the landing zone. | p.29 [3-3]; p.97 [5-57] |
| Acoustics | Idle: 45 dBA maximum at 1 ft. **No seek figure is given.** | p.17 [1-5] |
| Power | Idle 8 W; 9 W at 30% seeking. 12 V draws 0.5 A idle, 0.8 A seeking and 1.6 A at power-up. | p.14 [1-2]; p.22 [2-4] |
| Life | 10,000 start/stop cycles | p.17 [1-5] |

**Consistency checks.** These are my arithmetic, not the manual's.

- 35 × 512 B × 61.03 Hz = 1.094 MB/s of user data, against the raw 1.25 MB/s the manual quotes. The difference is ECC, headers and gaps.
- Track skew: 7 sectors × 468 µs = 3.28 ms, just over the 3.0 ms head-switch time.
- Cylinder skew: 15 sectors = 7.0 ms, just over the 6 ms single-track seek.
- So the skew values are each "switch time plus one sector", which is a good sign that the timings hang together.
- Appendix B says "last 243 cylinders" but 834 − 590 = 244. With 244, 590·105 + 244·84 − 417 spares = **82,029** exactly, so 243 is a typo.

## 2b. The ST225N (20SC), for a stepper variant

| Quantity | Value | Where |
|---|---|---|
| Geometry | 615 cylinders, 4 heads, 2 disks, 588 tpi, MFM | [SNM] PDF p.13 [4] |
| Seek: track-to-track / avg / max | **20 / 65 / 150 ms**. Apple's figure is 68 ms average. | [SNM] p.12 [3]; [APB] p.2 |
| Average seek definition | Measured over a 205-track (⅓-stroke) seek, inward plus outward | [S225] PDF p.11 |
| Rotation | 3,600 rpm (latency 8.33 ms) | [SNM] p.12–13 |
| Buffer / interleave | 1 KB FIFO; 1:1 interleave at 512 B (2:1 at 1,024 B). Average transfer 625 KB/s. | [SNM] p.12 [3]; p.21 [12] |
| Start/Stop command | Moves the heads to the shipping zone and back to track 0. **It does not stop the spindle.** | [SNM] p.66 [57] |
| Spin-up | The 12 V start-current figure runs to about 20 s. Apple says 20 s to start and 20 s to spin down. | [SNM] p.15 [6]; [APB] p.2 |
| **Actuator** | **"Helical-band rotary-actuator"** driven by an open-loop **stepper** | [S225] PDF p.9 |
| Stepping | A dedicated MPU ramps the step frequency to accelerate and decelerate. Single-step mode settles within 20 ms of the last pulse. | [S225] p.28; p.41 |
| Power-on recalibration | The drive switches from bipolar to unipolar stepping after about 40 revolutions. It then seeks in multiples of 8 tracks to find index tracks at cylinders 617 and −1. Ready within 24 s. | [S225] p.32; p.40 |

## 3. Where the sound comes from

**Seek noise (voice coil).**

- A seek is current into the voice-coil motor (VCM). The drive accelerates the head stack and then decelerates it, which on these drives is essentially bang-bang control.
- The force steps at seek start, at the accelerate-to-decelerate reversal, and at arrival and settle. Those steps excite the structural resonances of the actuator and housing.
- In Seagate's words: "the application of large amounts of current to the actuator motor to initially accelerate and then decelerate the head … can also undesirably set up vibrations in the disc drive housing" (US 6,449,117, https://patents.google.com/patent/US6449117B1/en).
- IBM measured a "strong correlation between rate-of-change of current and acoustic peaking". In other words, the click is excited by jerk. They saw an acoustic transfer function active from 100–1,000 Hz with a mild resonance near 2 kHz, on 2.5″ drives (US 5,901,009, https://patents.google.com/patent/US5901009A/en).
- Roush's acoustics primer adds three points (Jiang & Macioce, *Fundamentals of Hard Disk Drive Acoustics*, https://cdn.mediavalet.com/usva/roush/Rsrqc_YhbU-GP6sYr323gg/4WWZaqVt6EKK92EQL0k7_A/Original/Data-Storage.pdf):
  - Seek noise "is normally dominated by fewer tones that are related to the structural resonances of the head actuator assembly".
  - Those tones "remain fixed in frequency even if the disk is operated at different seek rates".
  - Level depends on "seek speed, the current profile applied to the voice coil motor, and the head actuator dynamics". Arm modes are "excited whenever the rotary actuated arm comes to a sudden stop".

**Synthesis rule for voice-coil seeks:**

- Keep a fixed bank of damped resonators: the actuator and arm modes plus housing modes.
- Kick the bank with an impulse at each force step: start, reversal and stop.
- Scale each impulse's amplitude by the size of the current step (the jerk).
- The pitch must not change with seek length. Seek length changes only the spacing and strength of the impulses.

**Crash stop and parking.**

- [QPM] confirms crash stops at both ends of travel and the electronic return into the landing zone at power-off (p.28–29). Power-off therefore gives one firm "thunk" into the stop, then the AIRLOCK vane latching.
- On ProDrives the stops are rubber bumpers. A healthy ProDrive makes an "expected pattern of click sounds at startup" (D. Brown, https://www.downtowndougbrown.com/2025/03/the-gooey-rubber-thats-slowly-ruining-old-hard-drives/).
- The manual explains those clicks: at power-on the drive reads calibration wedges on the inside and outside tracks ([QPM] p.30 [3-4]). So startup is spin-up, then the vane releases, then an outer↔inner calibration sweep, then ready.

**Stepper seeks (ST225N).**

- Every step pulse is a torque impulse. The rotor overshoots its detent and rings at the motor's natural frequency, typically 100–200 Hz for an unloaded 1.8° motor (https://www.linearmotiontips.com/what-is-stepper-motor-resonance-and-how-can-it-be-avoided/; on overshoot and ringing: https://www.motioncontroltips.com/why-do-stepper-motors-vibrate-ways-to-avoid-or-dampen-vibrations/).
- A seek is therefore a pulse train whose rate the MPU ramps up and back down ([S225] p.41). The sound is a buzz or chirp whose pitch follows the step rate, ending in a settle "clunk".
- This is categorically unlike the voice coil's two or three ticks, and it is why 1985 drives "grind".
- The fitted slope of about 0.21 ms per track (§4) implies a cruise step rate around 4–5 kHz on long seeks. That is my inference.

**Spindle.**

- Idle noise is "steady-state periodic tones" tied to "the spinning speed, number of bearing balls and imperfections in the bearing" (Roush, above).
- The fundamental is the rotation rate: **61.03 Hz** for the ProDrive and **60 Hz** for the ST225N. Imbalance excites 1× and its harmonics.
- Ball-bearing tones follow the standard kinematic formulas, where Nb is ball count, Bd ball diameter, Pd pitch diameter, α contact angle and fr the rotation rate (https://vibromera.eu/glossary/bearing-fault-frequencies/; Crowe, http://media.noria.com/downloads/ml/Crowe-Understanding.pdf):
  - BPFO = (Nb/2)·fr·(1 − (Bd/Pd)·cos α)
  - BPFI = (Nb/2)·fr·(1 + (Bd/Pd)·cos α)
  - FTF = (fr/2)·(1 − (Bd/Pd)·cos α)
  - BSF = (Pd/2Bd)·fr·(1 − ((Bd/Pd)·cos α)²)
- The motor's electromagnetic tones come from torque ripple at commutation-frequency harmonics, and from cogging at LCM(poles, slots)·fr. Researchers found the electromagnetic source dominates over the mechanical and aerodynamic ones (e.g. a 12-pole/9-slot HDD spindle study, https://link.springer.com/article/10.1007/s00542-014-2139-2; https://www.researchgate.net/publication/225697843_Motor_noise_generation_and_prediction_for_high_spinning_speed_hard_disk_drive).
- **Neither manual gives pole count, slot count or bearing geometry. Those are free parameters, so label them as assumptions in code.**
- For spin-up and spin-down, all of these lines sweep up or down with fr(t). The ProDrive reaches speed in about 4 s by its current profile ([QPM] p.23). Apple quotes 20 s each way for the boxed drives ([APB]).
- Calibrate the overall level against 45 dBA idle at 1 ft ([QPM] p.17).

## 4. Recommendation and the seek-time model

**Default: Quantum ProDrive 40S, 40 MB preset.** The geometry is 834 cylinders × 3 heads, with 35 spt on cylinders 0–589 and 28 spt on 590–833. That gives 82,029 blocks, or 82,020 as Apple formatted it.

**Seek model.** Quantum gives four points, not a curve: d = 1 → 6 ms, d = 278 (⅓ stroke) → 20 ms, d = 833 → 35 ms, and a random average of 19 ms ([QPM] p.15). **Both forms below are my fits.**

*(a) Physical piecewise model.* This is the one I recommend, because it yields event times for the sound.

    t(d) = ts + b·√d                         for d < dc     (bang-bang: accelerate then decelerate)
    t(d) = ts + b·√dc + (d − dc)·b/(2√dc)    for d ≥ dc     (with a coast at the velocity cap)
    ts = 5.1 ms,  b = 0.893 ms/√cyl,  dc = 273 cylinders

- It fits the d = 1, 278 and 833 points to within 0.01 ms.
- Its expected value over uniformly random seeks is **19.26 ms**, against the manual's 19. The average was not used to fit it, so this is an independent check.
- In physical terms, 1 cylinder = 25.4 µm at 1,000 tpi ([QPM] p.16). That gives peak acceleration a = 4·x/b² ≈ 127 m/s² (≈13 g) and a velocity cap ≈ 0.94 m/s. The coast slope gives the same velocity independently, so the model is self-consistent.
- Sound events per seek:
  - accelerate impulse at 0;
  - reversal at b·√d/2 for a short seek;
  - for a long seek, coast from b·√dc/2 until the decelerate impulse;
  - stop and settle ring at t − ts.
- d = 1 is position-mode, not bang-bang (US 6,449,117 notes that short seeks below about 100 tracks use position control). Play it as a single soft tick.

*(b) Smooth alternative.* t(d) = 5.309 + 0.6792·√d + 0.012111·d ms passes exactly through the three points and gives a random average of 19.15 ms. Use it if only timing is needed.

**Total access time per command:**

    command overhead (~0.3 ms)
    + t(Δcyl)
    + rotational latency (from modelled platter angle)
    + head switch 3.0 ms (zero if within the skew)
    + sectors / spt × 16.38 ms
    + bus time

- The ~0.3 ms overhead reads "a few hundred µs" from [QPM] p.115. It is an assumption.
- Apply DisCache hits for the 4 × 16 KB segments and the 16-block prefetch.
- With an Apple II SCSI card doing programmed I/O or DMA, the host side will likely limit throughput more than the 1.1 MB/s off the media.

**Stepper variant (20SC / ST225N, 20 MB).** This is a linear fit, also mine: t(d) = 20.53 + 0.2115·d ms. Against the manual's 20 / 65 / 150 ms it gives 20.7 / 63.9 / 150.4 ms.

**Gaps:**

- No seek-acoustics figure in either manual.
- No spindle pole/slot count or bearing geometry.
- No primary identification of the 160SC mechanism.
- The ProDrive spin-up time is 15 s in one place and 30 s in another.
