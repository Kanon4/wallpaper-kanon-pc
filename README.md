<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/name-dark.png">
    <img src="docs/name-light.png" width="600" alt="Wallpaper Kanon PC">
  </picture>
</h1>

<h3 align="center">Your videos and GIFs as a moving Windows wallpaper, in 2 to 3 MB of RAM</h3>

<p align="center">Free and open source, written in Rust</p>

<p align="center">
  <a href="../../releases/latest/download/wallpaper-kanon-pc.exe"><img src="docs/download.png" width="310" alt="Download for Windows, 0.7 MB, nothing to install"></a>
</p>

<p align="center">
  For Windows 10 and 11, 64-bit<br>
  <a href="README.ar.md">العربية</a>
</p>

<p align="center">
  <img src="docs/hero.webp" alt="A Windows desktop with a moving wallpaper. Every click on a picture in the small window changes it">
</p>

I wanted a moving wallpaper that doesn't eat my RAM. The well-known programs keep a complete video player running for it all day, and that takes 100 MB and more.

This one does the hard work only once. When you add a video or a GIF, it makes a light copy of it in a few seconds. From then on your graphics card plays that copy in the unit it has for videos, and the processor has almost nothing to do.

## Compared with the others

<p align="center">
  <img src="docs/benchmark.png" width="760" alt="RAM while playing: Wallpaper Kanon PC 1.8 MB, livewall 12 MB, Litely 32 MB, Wallpaper Engine 110 MB, Lively Wallpaper 221 MB">
</p>

Lively Wallpaper was measured on the same computer as this program, with the same two screens. The numbers with a star were published by others and come from other computers. You can read [where each of them is from and how the rest was measured](docs/details.md#the-comparison).

## When you can't see it

<p align="center">
  <img src="docs/covered.webp" alt="A browser window covers the wallpaper and the memory goes from 1.8 MB down to 0.2 MB. The browser is closed and the wallpaper plays again">
</p>

Open a browser over the wallpaper and it stops at once. Ten seconds later the part that plays the video is closed completely and only 0.2 MB stay in use. When you go back to the desktop, it continues where it was.

It also stops for games and films in full screen, so they get the whole computer, and while battery saver is on.

## One small window

<p align="center">
  <img src="docs/panel.png" width="742" alt="The window of the program: first a small square with a plus sign, then with three wallpapers and the settings open">
</p>

This is the whole program. Press the plus or drop a video or a GIF on the window, and click a picture to change the wallpaper. The small x takes a wallpaper out again. If you have more than one screen, the numbers at the bottom switch it on and off for each of them.

The gear opens the settings. There you choose if the program starts with Windows, and you see how much memory it needs right now.

## Get started

1. Download [wallpaper-kanon-pc.exe](../../releases/latest/download/wallpaper-kanon-pc.exe) and put it in a folder where it can stay. There is no installer.
2. Open it, press the plus and choose a video or a GIF.
3. After a few seconds it plays behind your desktop icons.

The file is not signed, so Windows may warn you the first time. Press "More info" and then "Run anyway". If you want to check the file before that, its SHA-256 is on the [release page](../../releases/latest).

MP4, MKV, WebM, MOV, AVI, WMV and GIF files work, and so does everything else that Windows itself can open.

## Good to know

There is no sound, and that is on purpose. The program never goes online, so there are no updates in the background and no statistics. It plays its own copy of your video, so you can delete the original.

A video file can be built to attack a computer. That is why videos are only opened in a locked sandbox that can't reach your files or the internet.

All measurements, when it plays and when it stops, and how to update or remove it are on the [details page](docs/details.md).

## How it works

It is one exe that runs as several small processes, and each of them lives only as long as it is needed. One watches your windows and takes 0.2 MB. Another one appears only while you can see the wallpaper, and a third one while the window is open.

A video is converted once, in a way that needs two pictures in memory where a normal player keeps eight or more. The copy is as sharp as your biggest screen can show it, and it is hard to tell from the original. While it plays on Windows 11, those pictures go from the decoder of the graphics card to the screen without being copied. The player contains no browser engine and no media library.

## Build it yourself

Install [Rust](https://rustup.rs) and the "Desktop development with C++" part of Visual Studio, then run:

```powershell
cargo build --release
```

The program is then in `target\release`, and `cargo test` runs the tests.

## How you can help

So far it was tested on Windows 11 with an NVIDIA card. If you have Windows 10 or an AMD card, please try it and tell me in an [issue](../../issues) how it went, also when everything works. And if you like it, leave a star, so that more people find it.

## License

[MIT](LICENSE). Use it, change it and share it. The wallpapers in the pictures were drawn for this page.
