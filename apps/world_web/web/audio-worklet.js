// Real-time AudioWorklet processor for Living Pixel World procedural ambient audio.
// Resamples interleaved 22.05kHz stereo PCM from Rust/WASM with clickless gain ramping.
const RING_CAP = 24576;

class LpwAudioProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.srcRate = options?.processorOptions?.srcRate || 22050;
    this.left = new Float32Array(RING_CAP);
    this.right = new Float32Array(RING_CAP);
    this.writeIdx = 0;
    this.readIdx = 0;
    this.frac = 0;
    this.buffered = 0;
    this.muted = false;
    this.gain = 0;
    this.lastL = 0;
    this.lastR = 0;
    this.reportCountdown = 0;

    this.port.onmessage = (event) => {
      const msg = event.data;
      if (!msg || typeof msg !== 'object') return;
      if (msg.type === 'samples' && msg.pcm) {
        if (msg.rate) this.srcRate = msg.rate;
        this.pushInterleaved(msg.pcm);
      } else if (msg.type === 'mute') {
        this.muted = !!msg.muted;
      } else if (msg.type === 'flush') {
        this.writeIdx = 0;
        this.readIdx = 0;
        this.frac = 0;
        this.buffered = 0;
        this.port.postMessage({ type: 'level', buffered: 0 });
      }
    };
  }

  pushInterleaved(pcm) {
    const frames = pcm.length >> 1;
    if (frames <= 0) return;
    // Drop oldest frames if ring would overflow so latency stays bounded.
    const free = RING_CAP - 1 - this.buffered;
    if (frames > free) {
      const drop = Math.min(this.buffered, frames - free);
      this.readIdx = (this.readIdx + drop) % RING_CAP;
      this.buffered -= drop;
    }
    let w = this.writeIdx;
    for (let i = 0; i < frames; i++) {
      this.left[w] = pcm[i * 2];
      this.right[w] = pcm[i * 2 + 1];
      w++;
      if (w === RING_CAP) w = 0;
    }
    this.writeIdx = w;
    this.buffered += frames;
  }

  process(_inputs, outputs) {
    const output = outputs[0];
    if (!output || !output.length) return true;
    const outL = output[0];
    const outR = output[1] || output[0];
    const step = this.srcRate / sampleRate;
    const targetGain = this.muted ? 0 : 0.42;
    const ramp = 0.0025;

    for (let i = 0; i < outL.length; i++) {
      // Smooth gain envelope avoids any click on pause/resume/mute.
      if (this.gain < targetGain) {
        this.gain = Math.min(targetGain, this.gain + ramp);
      } else if (this.gain > targetGain) {
        this.gain = Math.max(targetGain, this.gain - ramp);
      }

      if (this.buffered >= 2) {
        const idx0 = this.readIdx;
        const idx1 = idx0 + 1 === RING_CAP ? 0 : idx0 + 1;
        const t = this.frac;
        const l = this.left[idx0] + (this.left[idx1] - this.left[idx0]) * t;
        const r = this.right[idx0] + (this.right[idx1] - this.right[idx0]) * t;
        this.lastL = l;
        this.lastR = r;
        outL[i] = l * this.gain;
        outR[i] = r * this.gain;

        this.frac += step;
        if (this.frac >= 1) {
          const advance = Math.floor(this.frac);
          this.frac -= advance;
          const consume = Math.min(advance, this.buffered - 1);
          this.readIdx = (this.readIdx + consume) % RING_CAP;
          this.buffered -= consume;
        }
      } else {
        // Gentle exponential decay to silence on underrun — zero pop.
        this.lastL *= 0.96;
        this.lastR *= 0.96;
        outL[i] = this.lastL * this.gain;
        outR[i] = this.lastR * this.gain;
      }
    }

    if (++this.reportCountdown >= 6) {
      this.reportCountdown = 0;
      this.port.postMessage({ type: 'level', buffered: this.buffered });
    }
    return true;
  }
}

registerProcessor('lpw-audio-processor', LpwAudioProcessor);
