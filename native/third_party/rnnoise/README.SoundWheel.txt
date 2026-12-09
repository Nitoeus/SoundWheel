RNNoise v0.1.1 (https://github.com/xiph/rnnoise, tag v0.1.1, commit 6cbfd53).
Unmodified source files needed for rnnoise_process_frame; BSD-3-Clause, see COPYING.
Local change: the C99 variable-length arrays in celt_lpc.c (_celt_autocorr) and
pitch.c (pitch_search, remove_doubling) are fixed-size arrays (1024/2048 elements,
larger than any size RNNoise uses) because MSVC does not support VLAs. Marked "SoundWheel:".
