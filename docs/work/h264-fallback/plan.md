# H.264 fallback

Goal: show video on PCs that cannot decode HEVC. HEVC stays the default.

- [x] `device/h264.rs`: RTP (PT 123) to Annex-B pictures; SPS/PPS come in an `avc1` sample description
- [x] `device/offer.rs`: drop the HEVC entry from the offer
- [x] `viewer/`: `POST /codec {"h264":true}` (sticky: one stream, every viewer decodes H.264), `avc1.*` codec string
- [x] `web/video.js`: ask for H.264 when HEVC is not supported
- [x] Test: `cargo test`, then a real iPhone with a browser without HEVC

Evidence: offering no HEVC makes iOS 27 stream H.264 High 5.1 (spike with a real iPhone).

## Log

- 2026-12-24: real iPhone over USB, Chromium without HEVC: avc1.640033 shown; kept with a second
  viewer; back to hev1 10 s after the old viewer closed. A tab kept in the back/forward cache
  still counts as a viewer.
