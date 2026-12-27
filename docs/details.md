# Details

[Back to the main page](../README.md) | [العربية](details.ar.md)

## Memory

Measured with version 1.5.0 on Windows 11 with an RTX 2080 SUPER, with the wallpaper on two screens (2560x1440 and 1920x1080). While the wallpaper plays, the number in Task Manager moves between about 1 and 3 MB, and the table shows the average. When another program starts to use the graphics card, NVIDIA's driver grows inside this one too, and for a moment the number can be 10 to 27 MB. The program gives this memory back after a second.

| | Memory in Task Manager | Memory on the graphics card |
|---|---|---|
| Nobody can see the wallpaper | 0.2 MB | 0 MB |
| Full HD video, 60 frames per second | 1.8 MB | 20 MB |
| 2560x1440 video, 60 frames per second | 2.3 MB | 31 MB |
| 4K video on the same screens | 2.3 MB | 31 MB |

On Windows 11 the pictures go to the screens right from where the graphics card has decoded them. On Windows 10, and with a screen that shows fewer than 59 pictures per second, they have to be copied first. Then the program needs about 3 MB, and 26 to 42 MB on the graphics card.

The processor has next to nothing to do while the wallpaper plays, about 2 % of a single core. Besides that, the driver of the graphics card reserves memory for every program that shows video. Windows counts it as "commit size", and it is about 80 MB with this NVIDIA card and about 40 MB with an Intel chip. It is given back together with the rest when the wallpaper is covered.

## Work for the graphics card

A graphics card has a unit that does nothing but play videos, and this is what the wallpaper uses. On the same computer it is about 9 % busy with a 2560x1440 video at 60 frames per second, and 17 % with a 4K video on a 4K screen. This is the percentage that Task Manager shows for the program. The part of the card that games need has nothing to do.

If your screens are plugged into an NVIDIA card, the light copy of a video that is bigger than Full HD is stored as HEVC. According to [NVIDIA's table](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.0/nvdec-application-note/index.html), cards from the GTX 16 and RTX 20 series up to the RTX 40 series need only a little more than half of the time for it, and the GTX 10 series saves about 14 %. Only the RTX 50 series takes about 16 % longer with it. With H.264 the RTX 2080 SUPER would be 14 % and 30 % busy. HEVC needs more memory on the card, so such a copy is stored in two halves that the card decodes one after the other. This saves a fifth of the memory, and nobody can see it on the screen. A Full HD video is little work anyway, 8 % on this card, and as H.264 it needs less memory there. On all other cards every light copy is H.264, which practically every card can play.

## The comparison

The picture on the main page compares a Full HD video, because that is what most of the others have published. Only the row with 1440p is for a bigger one. Lively Wallpaper 2.8.1 from the Microsoft Store was measured on 24 December 2026 on the computer from above, with its own window closed. Every number is the sum of all processes of a program.

The numbers with a star come from other computers and other videos, so take them as a rough comparison.

| Program | Where the numbers are from |
|---|---|
| livewall | [manndevani/LiveWallpaper](https://github.com/manndevani/LiveWallpaper) |
| Litely | [GoSlowPoke168/Litely](https://github.com/GoSlowPoke168/Litely), its "Lowest memory" mode. The normal mode needs 39 MB of RAM |
| Wallpaper Engine | The memory is from a test by [Unknown Tech](https://unknown-technology.com/learn-the-truth-about-how-windows-customization-really-impacts-your-system/). Other tests say 23 to 343 MB, it depends on the wallpaper. The disk space is what [Steam](https://store.steampowered.com/app/431960/) asks for |

## When it plays and when it stops

| What you do | What the wallpaper does |
|---|---|
| You can see the desktop, or a part of it, on any screen | It plays |
| You use a browser or another program that covers it on every screen | It freezes at once, and after 10 seconds it leaves the memory |
| You play a game or watch a film in full screen, on any screen | It freezes on all screens, so that nothing slows you down |
| The computer is locked or the display is off | It freezes, and after 10 seconds it leaves the memory |
| Battery saver is on | It freezes |

Windows that lie next to each other count together, and every screen is looked at separately. A maximized window on one screen does not stop the wallpaper on the other one.

If the wallpaper does not appear, stutters, or stands still and none of this is the reason, `log.txt` in the folder `%LOCALAPPDATA%\Wallpaper Kanon PC` says what happened. Please add it when you open an [issue](../../../issues).

## The window

1. Click a wallpaper to switch to it. The green frame shows the active one.
2. The small x on a wallpaper removes it. If it was the active one, your normal wallpaper comes back. Your video file is not deleted.
3. If you have several screens, their numbers appear at the bottom, counted from left to right. Click a number to switch the wallpaper on that screen on or off.
4. Minimize hides the window and the wallpaper keeps playing. Click the icon next to the clock, or start the program again, to open the window.
5. The x at the top ends the program and brings your normal wallpaper back.
6. The gear opens the settings, and another click on it closes them.

A right click on the icon next to the clock opens a menu, where you can change the language. "Start with Windows" is there as well.

## What you need

Windows 10 (version 1607 or newer, LTSB 2016 included) or Windows 11, 64-bit, and a graphics card that can play H.264, which practically all can. The program does not need administrator rights. Keep it on your own computer, because it cannot prepare videos when it lies on a network drive.

For some videos, such as HEVC, Windows needs a codec from the Microsoft Store. The program tells you when it is missing.

The light copy is often about as big as your video, and two or three times as big if everything in it moves, like in heavy rain. You can delete the original. If you keep it where it is, the program can make a better copy by itself later, for example when you connect a bigger screen.

## GIF and HDR

The pictures of a GIF stay as long as the file says. A small GIF is made bigger when you add it: pixel art keeps its sharp squares, and everything else becomes smooth. Transparent places are black.

HDR videos are shown in normal colors. The kind that many phones record (HLG) looks a little dark, like in the programs of Windows itself.

## Videos from strangers

A video file can be built to attack the part of Windows that reads videos. Such bugs are found and repaired there regularly. That is why this program never reads a video with your rights. It does so in a locked room (an AppContainer sandbox) that cannot reach your files, the internet or other programs, and what comes out of it is checked before it is shown. Nobody can promise that a program has no holes at all, so keep Windows and the driver of your graphics card up to date.

## Update

End the program with the x, replace the file with the new one and start it. Your wallpapers stay.

## Remove

Right click the icon next to the clock, switch "Start with Windows" off and choose Exit. Then delete the file you downloaded and the folder `%LOCALAPPDATA%\Wallpaper Kanon PC`. Nothing else is left on your computer.
