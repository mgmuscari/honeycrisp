// The sound output, as the desktop's AudioOut: the page pushes samples,
// the audio thread pulls them. Playback waits for `prefill` samples before
// starting, and on an underrun holds the last sample (no snap to zero) and
// re-buffers. It reports [queued, received] so the page can pace itself.
// Samples come at `rate`; if the context runs at another rate they are
// stepped through at rate / sampleRate.

class HoneycrispOut extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { prefill, rate } = options.processorOptions;
    this.prefill = prefill;
    this.step = rate / sampleRate;
    this.q = new Float32Array(1 << 16);
    this.head = 0; // read index
    this.len = 0;
    this.pos = 0; // fraction of a sample consumed
    this.last = 0;
    this.primed = false;
    this.received = 0;
    this.blocks = 0;
    this.port.onmessage = (e) => {
      const s = e.data, cap = this.q.length;
      for (let i = 0; i < s.length; i++) {
        if (this.len === cap) { this.head = (this.head + 1) % cap; this.len--; } // full: drop the oldest
        this.q[(this.head + this.len) % cap] = s[i];
        this.len++;
      }
      this.received += s.length;
    };
  }

  process(_inputs, outputs) {
    const out = outputs[0], ch0 = out[0], cap = this.q.length;
    for (let i = 0; i < ch0.length; i++) {
      if (!this.primed && this.len >= this.prefill) this.primed = true;
      let v = this.last;
      if (this.primed) {
        if (this.len > 0) {
          v = this.q[this.head];
          this.pos += this.step;
          while (this.pos >= 1 && this.len > 0) { this.pos -= 1; this.head = (this.head + 1) % cap; this.len--; }
        } else {
          this.primed = false;
        }
      }
      this.last = v;
      ch0[i] = v;
    }
    for (let c = 1; c < out.length; c++) out[c].set(ch0);
    if (++this.blocks % 4 === 0) this.port.postMessage([this.len, this.received]);
    return true;
  }
}

registerProcessor("honeycrisp-out", HoneycrispOut);
