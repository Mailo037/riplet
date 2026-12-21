# Audio engine limits

Riplet keeps microphone and imported recordings as mono PCM at up to 16 kHz. A microphone session is limited to 30 minutes, which bounds the in-memory buffer to about 115 MB. Paused microphone time is discarded and does not create silence in the recording.

Local file import accepts WAV, MP3, FLAC, M4A with AAC audio, and OGG Vorbis files up to 250 MB and 30 minutes. The decoder reads one packet at a time and checks cancellation before each packet. Video tracks, URLs and shell commands are not accepted.

The fast mode transcribes with the speech model and skips the text model. Long text-model requests are split at whitespace into pieces of at most 6,000 bytes. Each piece uses the same dictionary and style prompt, then the results are joined in order. A failed piece leaves the original raw transcript available to the caller.
