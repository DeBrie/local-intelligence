# Playground sample files

The Android app copies these bundled files from APK assets into its cache. iOS reads them from the app bundle. The native entry points pass the directory to React Native as `samples`. The models process each file locally.

- [Rail ticket](samples/ticket.png) is a fictional document typeset for OCR. Its four lines give the railway, route, departure time and platform.
- [Announcement](samples/announcement.wav) is a mono 24 kHz PCM16 file synthesized with [Kokoro INT8](../../sdks/models/audio/README.md) using the `af_heart` voice. The text is “The next train to Brighton leaves from platform six.”
- [Retriever](samples/retriever.jpg) was created with the built-in image generation tool and exported as a 900 × 600 JPEG for classification and detection.

The image prompt was “A natural landscape photograph in 3:2 of a single golden retriever sitting on a green lawn, looking at the camera. Full body and paws visible, centered, fills most of the height. Soft afternoon sunlight, defocused trees in the background. No text, people, collar, or watermark.”

## Image Search

The collection includes the retriever and five unmodified [scikit-image v0.25.2 sample photos](https://github.com/scikit-image/scikit-image/tree/v0.25.2/skimage/data). The linked dataset notes document each source.

| File | Subject and credit |
| --- | --- |
| [chelsea.png](samples/chelsea.png) | [Chelsea the cat](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.chelsea), Stefan van der Walt, CC0 |
| [coffee.png](samples/coffee.png) | [Coffee at Pikolo Espresso Bar](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.coffee), Rachel Michetti, CC0 |
| [astronaut.png](samples/astronaut.png) | [Astronaut Eileen Collins](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut), NASA, public domain |
| [rocket.jpg](samples/rocket.jpg) | [Falcon 9 launch](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.rocket), SpaceX, public domain |
| [hubble_deep_field.jpg](samples/hubble_deep_field.jpg) | [Hubble eXtreme Deep Field](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.hubble_deep_field), NASA, public domain |

Open **Vision → Image Search** and tap **Search photos**. The first search downloads and verifies [CLIP](../../sdks/VISUAL.md#search-images-by-text-or-another-image) (156 MB). Try **Pets**, **Space** and **Coffee**, or type your own description. Tap a thumbnail and search again to rank the other photos by similarity. The scores are cosine similarities. They are most useful for comparing results within the same search.

**Use my photos** replaces the sample set with up to 24 photos selected through the system picker. For a reference outside the set, switch to **Photo** and tap **Choose a query photo**. Use JPEG or PNG images. The picker requests compatible versions up to 1,280 pixels per side and may create temporary files in the app cache. The demo keeps vectors in memory while this screen is open. Changing the collection clears them. **Remove CLIP from device** deletes the model download.
