# Selectable desktop JPEG encoder

Date: 2026-11-27

The existing Software encoder remains the default at quality 60. On Windows x64 the capture thread loads oneVPL on demand for Quick Sync. It uses one hardware session per active output size and quality, with an NV12 input surface and a per-frame synchronization wait of 100 ms. An initialization or encode failure retries the frame in Software and delays the next hardware attempt for 30 seconds.

Runtime loading keeps the executable usable without Intel hardware or a dispatcher. An external ffmpeg process would add encoder pipe buffering and process lifecycle to live capture. The chosen path uses the existing capture frames, accepts the CPU cost of the NV12 conversion, and keeps the existing MJPEG protocol.

The latest raw frame is retained so new settings can apply while the desktop is still. Desktop switches discard this frame and release the hardware session, allowing the next frame to establish the encoder for the new desktop.
