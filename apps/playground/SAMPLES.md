# Playground sample files

The Android app copies these bundled files from APK assets into its cache. iOS reads them from the app bundle. The native entry points pass the directory to React Native as `samples`. The models process each file locally.

- [Rail ticket](samples/ticket.png) is a fictional document typeset for OCR. Its four lines give the railway, route, departure time and platform.
- [Announcement](samples/announcement.wav) is a mono 24 kHz PCM16 file synthesized with [Kokoro INT8](../../sdks/models/audio/README.md) using the `af_heart` voice. The text is “The next train to Brighton leaves from platform six.”
- [Retriever](samples/retriever.jpg) was created with the built-in image generation tool and exported as a 900 × 600 JPEG for classification and detection.

The image prompt was “A natural landscape photograph in 3:2 of a single golden retriever sitting on a green lawn, looking at the camera. Full body and paws visible, centered, fills most of the height. Soft afternoon sunlight, defocused trees in the background. No text, people, collar, or watermark.”
