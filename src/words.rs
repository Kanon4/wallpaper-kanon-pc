//! Every word the user can read, in Arabic and English.

use crate::converter::Failure;
use crate::player::Trouble;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// What the user prefers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LanguageChoice {
    /// The language of Windows.
    #[default]
    Automatic,
    Arabic,
    English,
}

impl LanguageChoice {
    pub fn code(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::Arabic => "ar",
            Self::English => "en",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "ar" => Self::Arabic,
            "en" => Self::English,
            _ => Self::Automatic,
        }
    }

    pub fn is_arabic(self) -> bool {
        const PRIMARY_LANGUAGE: u16 = 0x3FF;
        const ARABIC: u16 = 0x01;
        match self {
            Self::Automatic => (unsafe { GetUserDefaultUILanguage() }) & PRIMARY_LANGUAGE == ARABIC,
            other => other == Self::Arabic,
        }
    }

    pub fn words(self) -> &'static Words {
        if self.is_arabic() { &ARABIC } else { &ENGLISH }
    }
}

pub struct Words {
    pub open: &'static str,
    pub start_with_windows: &'static str,
    /// Shown in the other language, for people who ended up in the wrong one.
    pub other_language: &'static str,
    pub exit: &'static str,
    pub still_here_title: &'static str,
    pub still_here: &'static str,
    pub hide: &'static str,
    pub exit_hint: &'static str,
    pub add: &'static str,
    pub remove: &'static str,
    pub screen: &'static str,
    pub settings: &'static str,
    pub memory: &'static str,
    /// `{}` is a number.
    pub megabytes: &'static str,
    pub videos: &'static str,
    pub all_files: &'static str,
    pub cannot_start: &'static str,
    pub not_as_administrator: &'static str,
    no_room: &'static str,
    cannot_play: &'static str,
    not_a_video: &'static str,
    missing_codec: &'static str,
    damaged: &'static str,
    disk_full: &'static str,
    no_encoder: &'static str,
    no_sandbox: &'static str,
}

impl Words {
    pub fn failure(&self, failure: Failure) -> &'static str {
        match failure {
            Failure::NotAVideo | Failure::NotHere => self.not_a_video,
            Failure::MissingCodec => self.missing_codec,
            Failure::Damaged => self.damaged,
            Failure::DiskFull => self.disk_full,
            Failure::NoEncoder => self.no_encoder,
            Failure::NoSandbox => self.no_sandbox,
        }
    }

    pub fn trouble(&self, trouble: Trouble) -> &'static str {
        match trouble {
            Trouble::NoRoom => self.no_room,
            Trouble::CannotPlay => self.cannot_play,
        }
    }
}

static ENGLISH: Words = Words {
    open: "Open",
    start_with_windows: "Start with Windows",
    other_language: "العربية",
    exit: "Exit",
    still_here_title: "Still here",
    still_here: "Your wallpaper keeps playing. Click this icon to open the window again.",
    hide: "Hide. The wallpaper keeps playing",
    exit_hint: "Exit and bring your normal wallpaper back",
    add: "Choose a video or a GIF",
    remove: "Remove. Your own file stays where it is",
    screen: "Show the wallpaper on this screen",
    settings: "Settings",
    memory: "Memory in use",
    megabytes: "{} MB",
    videos: "Videos and GIFs",
    all_files: "All files",
    cannot_start: "The program could not start. Please try again in a moment.",
    not_as_administrator: "Please open the program with an ordinary double click, not as administrator. It does not need these rights. If this message comes back, restart the computer.",
    no_room: "Windows did not make room for the wallpaper behind the desktop icons. Please restart the computer.",
    cannot_play: "The graphics card could not play the wallpaper. A driver update may help.",
    not_a_video: "Windows cannot read this file as a video.",
    missing_codec: "Windows is missing the codec for this video. For HEVC or AV1 it is in the Microsoft Store.",
    damaged: "This video is damaged and stops in the middle.",
    disk_full: "There is not enough free space on the disk.",
    no_encoder: "This video could not be prepared on this computer.",
    no_sandbox: "Windows could not isolate this video from your files, so it was not opened. If this program is on a network drive, copy it to your computer.",
};

static ARABIC: Words = Words {
    open: "فتح",
    start_with_windows: "التشغيل مع ويندوز",
    other_language: "English",
    exit: "خروج",
    still_here_title: "البرنامج لسه شغال",
    still_here: "الخلفية مستمرة. اضغط على الأيقونة دي علشان تفتح النافذة تاني.",
    hide: "إخفاء، والخلفية تفضل شغالة",
    exit_hint: "خروج، وترجع خلفيتك الأصلية",
    add: "اختار فيديو أو GIF",
    remove: "حذف من هنا بس، وملفك الأصلي مكانه",
    screen: "عرض الخلفية على الشاشة دي",
    settings: "الإعدادات",
    memory: "استهلاك الرامات",
    megabytes: "{} ميجا",
    videos: "فيديوهات و GIF",
    all_files: "كل الملفات",
    cannot_start: "البرنامج ماقدرش يبدأ. جرب تفتحه تاني بعد شوية.",
    not_as_administrator: "افتح البرنامج بدبل كليك عادي، مش كمسؤول. هو مش محتاج الصلاحيات دي. لو الرسالة ظهرت تاني، اعمل ريستارت للجهاز.",
    no_room: "ويندوز ما فتحش مكان للخلفية ورا أيقونات سطح المكتب. اعمل ريستارت للجهاز.",
    cannot_play: "كارت الشاشة مش قادر يشغل الخلفية. ممكن تحديث التعريف يحل المشكلة.",
    not_a_video: "ويندوز مش قادر يقرأ الملف ده كفيديو.",
    missing_codec: "ناقص عندك الكوديك بتاع الفيديو ده. لو نوعه HEVC أو AV1 هتلاقيه في متجر مايكروسوفت.",
    damaged: "الفيديو ده تالف وبيقف في النص.",
    disk_full: "مفيش مساحة كافية على الهارد.",
    no_encoder: "الفيديو ده ماينفعش يتجهز على الجهاز ده.",
    no_sandbox: "الفيديو ما اتفتحش، لأن ويندوز ماقدرش يعزله عن ملفاتك. لو البرنامج نفسه على درايف شبكة، انسخه على جهازك.",
};
