// Capture locally, then ask the browser's decoder for mono 16 kHz PCM.
export function recorder(button, submit, fail) {
  let context,
    recording,
    timer,
    source,
    answer,
    revision = 0;
  function release() {
    clearTimeout(timer);
    recording?.stream.getTracks().forEach((track) => track.stop());
    recording = null;
    button.textContent = 'Start recording';
  }
  function close() {
    revision++;
    release();
    context?.close();
    context = source = answer = null;
  }
  function stop() {
    if (!recording) {
      close();
      fail('Recording cancelled.');
      return;
    }
    if (recording.state === 'recording') recording.stop();
    clearTimeout(timer);
    button.disabled = true;
  }
  async function start() {
    close();
    const current = revision;
    button.textContent = 'Cancel';
    let stream;
    try {
      context = new AudioContext();
      await context.resume();
      if (revision !== current) return;
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { channelCount: 1 },
      });
      if (revision !== current) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      recording = new MediaRecorder(stream);
      const chunks = [];
      recording.ondataavailable = (event) => chunks.push(event.data);
      recording.onerror = () => {
        if (revision === current) {
          close();
          fail('Recording failed. Check your microphone and try again.');
        }
      };
      recording.onstop = async () => {
        if (revision !== current) return;
        release();
        try {
          const decoder = new OfflineAudioContext(1, 16000, 16000);
          const buffer = await decoder.decodeAudioData(
            await new Blob(chunks).arrayBuffer(),
          );
          if (revision === current)
            submit(buffer.getChannelData(0).slice(0, 160000));
        } catch {
          if (revision === current)
            fail('Could not decode audio. Try recording a longer question.');
        }
      };
      recording.start();
      button.textContent = 'Stop recording';
      timer = setTimeout(stop, 10000);
    } catch {
      stream?.getTracks().forEach((track) => track.stop());
      if (revision === current) {
        close();
        fail(
          'Microphone unavailable. Check site permission, HTTPS and browser recording support.',
        );
      }
    }
  }
  function play(audio = answer) {
    answer = audio;
    const buffer = context.createBuffer(
      1,
      audio.samples.length,
      audio.sampleRate,
    );
    buffer.copyToChannel(audio.samples, 0);
    source?.stop();
    source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    context.resume();
    source.start();
  }
  return { start, stop, play, close };
}
