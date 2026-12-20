# Hangar 07 guard voices

These synthetic lines were generated offline using Piper TTS 1.9.2. The voice models are not bundled. The following model cards list CC0 source datasets.

- [English • Joe](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/joe/medium/MODEL_CARD)
- [English • Kathleen](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/kathleen/low/MODEL_CARD)
- [German • Thorsten](https://huggingface.co/rhasspy/piper-voices/blob/main/de/de_DE/thorsten/medium/MODEL_CARD)
- [German • Kerstin](https://huggingface.co/rhasspy/piper-voices/blob/main/de/de_DE/kerstin/low/MODEL_CARD)

The four files in src ending in .pcm each contain five consecutive mono clips at 24 kHz. Each clip starts with a little-endian u32 byte count followed by signed 16-bit little-endian PCM. The clip order is challenge, final warning, arrest, investigation and combat.

The local language setting selects a pair of voices. Each guard has a fixed voice and playback speed. Directional stereo follows the listener's heading and the speaker's position. Dialogue reduces the volume of weapon effects. The Linux client sends the stereo stream to pacat, pw-cat or aplay. Subtitles work independently of the audio backend.
