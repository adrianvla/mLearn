# Visual reference

What screens look like is decided by the approved pictures here and by [DESIGN-RUBRIC.md](../../DESIGN-RUBRIC.md).
What they do is decided by [SPEC.md](SPEC.md) and [FEATURES.md](FEATURES.md). The late v2 application is no
reference for either.

## Approved pictures

The maintainer arranged and edited 21 pictures. They are in [`screenshots/`](screenshots/).

| Surface | Directory | Pictures |
|---|---|---:|
| Inspector | [`screenshots/inspector/`](screenshots/inspector/) | 3 |
| Messenger | [`screenshots/messenger/`](screenshots/messenger/) | 2 |
| Reader and text recognition | [`screenshots/reader/`](screenshots/reader/) | 8 |
| Watch and subtitles | [`screenshots/watch/`](screenshots/watch/) | 4 |
| Desktop overlays | [`screenshots/overlay/`](screenshots/overlay/) | 2 |
| Settings | [`screenshots/other/`](screenshots/other/) | 2 |

- **They show the wanted arrangement of one surface in one state:** hierarchy, controls, relative place,
  spacing, density and visual language. Follow these closely. A layout that adapts, readable content, native
  behavior and accessibility come before exact pixels.
- **They are no proof that anything worked.** They were composed by hand. Behavior is checked separately.
- **A control that the catalogue requires and a picture omits** is reported as a conflict about its place. It is
  neither dropped nor put back in silence.
- **A surface without a picture has no approved look.** It gets a plain, accessible, working presentation from the
  shared components, and its look waits for the maintainer. Nobody fills the gap with a design of their own or
  with an old screen.
- **Only the maintainer approves or replaces a picture.**

New pictures are checked for private conversations, credentials and content under copyright before they are
committed. No real learning profile is opened to take one.

## Limits

- Browser extensions, overlays over other browsers and transparent floating inspection windows exist on the desktop
  only. Phones need no picture and no test for them.
- A missing picture does not hold up work on behavior.
