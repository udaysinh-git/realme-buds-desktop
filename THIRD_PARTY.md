# Third-party material

## Icons

The SVG icons in `ui/icons/` come from Fluent UI System Icons (regular, 20 px grid), compiled
into the binary at build time.

- Source: https://github.com/microsoft/fluentui-system-icons
- Licence: MIT

```
MIT License

Copyright (c) 2020 Microsoft Corporation

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

| File | Fluent icon |
| --- | --- |
| `refresh.svg` | Arrow Clockwise |
| `more.svg` | More Horizontal |
| `back.svg` | Arrow Left |
| `bolt.svg` | Flash |
| `pc.svg` | Laptop |
| `phone.svg` | Phone |
| `game.svg` | Games |
| `hd.svg` | Music Note 2 |
| `boost.svg` | Speaker 2 |
| `dual.svg` | Phone Laptop |
| `autoplay.svg` | Play Circle |
| `answer.svg` | Call Inbound |
| `touch.svg` | Tap Single |
| `devices.svg` | Phone Desktop |
| `headphones.svg` | Headphones (reference only; the tray icon is drawn in code) |
| `chevron.svg` | Chevron Right |

## Libraries

Slint (used under its Royalty-free licence 2.0 for desktop applications, or GPL-3.0), tray-icon,
ksni, zbus, the `windows` crate, the objc2 crates and `png`. Their licences ship with their
sources on crates.io.

Slint's royalty-free licence asks desktop apps to show attribution, for example an "About" entry
or a note in the README. This README section is that note: the window is built with Slint
(https://slint.dev).
