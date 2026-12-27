# Changelog

All important changes of this project are listed here. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the version numbers follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.5.0] - 2026-12-27

### Added

- GIF files work. Choose one or drop it on the window, like a video. Each picture stays as long as the file says. A small GIF is made bigger while it is added: pixel art keeps its sharp squares, and everything else becomes smooth. While it plays it needs as little memory as a video.
- Windows 10 from version 1607 on, so LTSB 2016 as well. The oldest one was 1803 before. On older versions the window would have been blurry on a screen with 150 % scaling, and most videos would have stuttered.

### Changed

- The wallpaper looks like your video now. Somebody wrote to me that some videos looked compressed, and that was true: in dark and smooth places like smoke, fog or a night sky, fine detail was lost, small squares appeared, and every two seconds the picture jumped a little. The light copy is much more exact now. It takes about twice as much space on the disk, and less than 0.05 MB more of memory.
- Wallpapers that you already have get such a copy by themselves, as long as the original video is still in its place. This begins when the wallpaper has been playing for a minute, and the old copy stays until the new one has shown that it works. If you have deleted the video, everything stays as it is. The same goes for a video that is only in the cloud, for example in OneDrive, because nothing is downloaded for this.
- The same happens when you connect a bigger screen. Until now you had to remove the wallpaper and add it again.
- The program looks at every copy while it is being made. If the encoder of a graphics card works less exactly than it was told to, another way is tried.

### Fixed

- HDR videos lost their colors and became green if the graphics card could not help with preparing them.
- If the driver of the graphics card crashes while a video is being prepared, the program tries again without the card. Before, there was only a message.
- The percentage does not go back to 0 any more when a video needs a second attempt.

## [1.4.3] - 2026-12-26

### Changed

- The program needs less memory while a wallpaper plays: 1.8 MB instead of 2.1 with a Full HD video, and 2.3 MB instead of 3.0 with a 2560x1440 one. Nearly all of it belongs to the driver of the graphics card, and a part of that is only used now and then. The program finds out which part this is and gives it back to Windows several times per second. The processor and the graphics card have as much work as before.

### Fixed

- When another program kept the graphics card very busy, the wallpaper went over to copying its pictures and stayed like that until something was changed or the program was started again. Copying needs more memory and about four times as much of the processor. Now the program tries the light way again after ten minutes. If the computer is really too slow for it, it tries less and less often.

Nothing has to be added again.

## [1.4.2] - 2026-12-26

Two people told me that the wallpaper stuttered on their computers, and a third one saw no wallpaper at all on Windows 10. Thank you! I looked for the causes, and this is what I found and repaired.

### Fixed

- On some laptops the wallpaper showed only one or two pictures per second. If the driver of the graphics card needed a little more than a millisecond for a picture, the program believed that there was a limit for the pictures per second in its settings, and left out more and more of them. Now it can tell a slow driver from a limit.
- On a computer with two graphics cards the wallpaper could run on the wrong one, if Windows or the driver prefers that card for programs. Then every picture had to travel to the other card, and the video stuttered. Now the program always finds out which card a screen is really plugged into.
- Videos play evenly, also films with 24 pictures per second. The pictures follow the rhythm of the screen now. Before, some of them were left out and others stayed twice as long, in short bursts every few seconds.
- The first pictures of a video do not rush any more. The first one takes longer than the others, and the ones after it tried to catch up.
- On Windows 10, and on Windows 11 before version 24H2, the wallpaper could end up in an invisible window of the desktop. The program looked as if everything was fine, but there was nothing to see.
- If a wallpaper could not be played, the program said nothing for half a minute, and every click started that time again. Now there is a message right away, and it disappears as soon as the wallpaper plays.
- After a crash or a restart of Explorer the old wallpaper went on playing where nobody could see it, next to the new one, until the program was closed.

### Changed

- On Windows 11 the pictures go to the screens without being copied. If that turns out to be too slow on a computer, the program goes back to copying by itself. With a card from AMD it always copies, because some of their drivers spoil the upper lines of the picture otherwise.
- If a wallpaper cannot be played in the usual way, the program tries two other ways before it gives up. Old drivers from NVIDIA and AMD that can show a video black or in the wrong place get another kind of pictures from the start.
- The log says which Windows, screens and graphics cards there are, how old the drivers are, and how the first 600 pictures went. If a wallpaper stutters or does not appear on your computer, please send me this file: `%LOCALAPPDATA%\Wallpaper Kanon PC\log.txt`.

Nothing has to be added again, and the program needs as little memory as before.

## [1.4.1] - 2026-12-25

The first version that was published. The ones below it were steps on the way.

### Security

- Files that somebody has put next to the program can not bring foreign code into it any more. Windows reads such files by itself when a program starts.

Nothing else has changed. The wallpapers stay, and the program needs as little memory as before.

## [1.4.0] - 2026-12-25

### Changed

- A video that is bigger than Full HD needs about a fifth less memory on an NVIDIA card: 31 MB instead of 39 for one with 2560x1440, and 53 instead of 67 for a 4K screen. The light copy is stored in two halves, an upper and a lower one, and the card decodes them one after the other. On the screens there is no border between them.
- This costs a little in other places. With a 2560x1440 video at 60 pictures per second, the part of the card that plays videos is about 9 % busy instead of 7.5, the program needs 3.0 MB of memory instead of 2.6, and the light copy is 5 % bigger.
- With a Full HD video the program needs 2.1 MB of memory while it plays instead of 2.5.
- Memory that the driver of the graphics card takes for a moment is given back after one second instead of five.

The first two points are for videos that are added from now on. Wallpapers that are already there keep playing as before. Remove one and add it again to get the new light copy.

## [1.3.0] - 2026-12-24

### Changed

- The program needs less than half of the memory: about 2.6 MB while a wallpaper plays instead of 6, and 0.2 MB instead of 1.2 when nobody can see it. The open window adds 0.2 to 0.7 MB instead of 1.5.
- On Windows 11 the pictures go to the screens right from where the graphics card has decoded them. Nothing is copied any more. The card needs less of its own memory, 20 MB instead of 26 for a video with 1920x1080 and 39 MB instead of 50 for one with 2560x1440. The part of the card that games need has nothing to do. The processor needs 1.2 % of one core instead of 6.
- The wallpaper appears a little sooner after the start.
- On computers with an NVIDIA card, a video with up to 1920x1200 at 60 pictures per second is stored as H.264 again. The card needs 9 MB less memory for it. Bigger videos stay in HEVC, because there the card has much less work with it.
- If the new way does not get along with a computer, the program goes back to the old one by itself.

Wallpapers that are already there keep playing and need less memory too. Nothing has to be added again.

## [1.2.0] - 2026-12-24

### Changed

- An NVIDIA card has less work while a wallpaper plays. An RTX 2080 SUPER needs only a little more than half of the time: for a video with 2560x1440 at 60 pictures per second, Task Manager shows 7.5 % instead of 14 %, and for a 4K screen 16 % instead of 30 %. The other cards of the GTX 16 and RTX 20 series and newer should gain about as much, the GTX 10 series only a little. The light copy is stored as HEVC on these computers. The picture is as good as before, and so is the memory in Task Manager. The card uses 13 MB more of its own memory.
- This is for videos that are added from now on. Wallpapers that are already there keep playing as before. Remove one and add it again to get the new light copy.

## [1.1.2] - 2026-12-24

### Fixed

- A video with very few pictures can be the wallpaper too, for example a slide show with one picture every ten seconds.
- The tile of a video that fades in from black gets its real picture as soon as the video is ready. Before, it stayed black until the window was opened again.
- If other windows cover the wallpaper when the program starts, the video is not loaded before somebody can see it.
- The window and the wallpaper always end together with the program, also when another tool has put the program into a job of its own.

### Security

- A program that was started as administrator and cannot give these rights back does not go on with them any more. It says how to open it instead. Another program of the user could have caused this on purpose.

## [1.1.1] - 2026-12-24

### Removed

- The small line in the settings that said how much of the memory belongs to the open window. The number is still the one of the whole program.

## [1.1.0] - 2026-12-24

### Added

- A gear in the window. It opens the settings below the wallpapers: a box that decides whether the program starts with Windows, and how much memory the whole program uses at this moment.

### Changed

- When the window grows, its upper edge stays where it is.

### Fixed

- "Start with Windows" had a tick in the menu next to the clock although it was switched off in Task Manager. Now the tick shows what Windows is really going to do, and setting it in the program takes back what Task Manager was told.

## [1.0.0] - 2026-12-24

The first version.

### Added

- Plays a video as the wallpaper of Windows, behind the desktop icons, with about 6 MB of memory. When nobody can see it, about 1 MB is left.
- A small square window with a plus sign that grows with every wallpaper. Videos can also be dropped on it.
- Every video is prepared once: a light copy in the size of the biggest screen, made by the graphics card if possible.
- A small x on every wallpaper that removes it and brings the normal wallpaper back.
- The wallpaper on one screen or on several, chosen with one click for each.
- It freezes and then leaves the memory when windows cover it, when the computer is locked and when the display is off. It freezes for full screen programs and for battery saver.
- An icon next to the clock with a menu: open, start with Windows, language, exit.
- Arabic and English, light and dark, following the settings of Windows.

### Security

- Videos are only read inside a sandbox without any permission, an AppContainer with a desktop of its own, because a prepared file can attack the parts of Windows that read videos.
- Libraries are loaded from the folder of Windows only, so a false DLL in the downloads folder has no effect.
- Everything that comes from outside is checked before it is used: the times in a video, every frame of the light copy, dropped files, messages from other programs and the settings.
- A broken video cannot fill the disk, block the videos after it or keep the graphics card busy.
- When the program is started as administrator, it starts itself again without these rights.
- Control Flow Guard and overflow checks are on.
