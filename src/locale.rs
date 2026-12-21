//! Texts in English and Russian, and numbers in the form of these languages.

use crate::system;
use crate::tree::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Language {
    En,
    Ru,
}

pub struct Text {
    language: Language,
    units: [&'static str; 5],
    kinds: [&'static str; 7],
    pub question: &'static str,
    pub local_disk: &'static str,
    pub removable_disk: &'static str,
    pub choose_folder: &'static str,
    pub drop_folder: &'static str,
    pub scanning: &'static str,
    pub stop: &'static str,
    pub back: &'static str,
    pub up: &'static str,
    pub again: &'static str,
    pub contents: &'static str,
    pub large_files: &'static str,
    pub nothing: &'static str,
    pub rest: &'static str,
    pub rest_help: &'static str,
    pub locked: &'static str,
    pub open: &'static str,
    pub show: &'static str,
    pub recycle: &'static str,
    pub protected: &'static str,
    pub select_help: &'static str,
    pub sure: &'static str,
    pub sure_help: &'static str,
    pub programs_help: &'static str,
    pub cancel: &'static str,
    pub moving: &'static str,
    pub moved: &'static str,
    pub open_bin: &'static str,
    pub not_moved: &'static str,
    pub not_shown: &'static str,
    pub not_scanned: &'static str,
    pub no_graphics: &'static str,
}

static ENGLISH: Text = Text {
    language: Language::En,
    units: ["B", "KB", "MB", "GB", "TB"],
    kinds: [
        "Video",
        "Pictures",
        "Sound",
        "Documents",
        "Archives",
        "Programs",
        "Other",
    ],
    question: "What takes the space?",
    local_disk: "Local disk",
    removable_disk: "Removable disk",
    choose_folder: "Choose a folder…",
    drop_folder: "or drop a folder here",
    scanning: "Looking through",
    stop: "Stop",
    back: "Disks",
    up: "Up",
    again: "Scan again",
    contents: "Folders",
    large_files: "Large files",
    nothing: "Nothing here",
    rest: "Hidden by Windows",
    rest_help: "This space is taken by folders that Windows does not let programs into, by restore \
        points and by the disk itself.",
    locked: "Locked folder",
    open: "Open",
    show: "Show in Explorer",
    recycle: "Move to Recycle Bin",
    protected: "Windows or your account needs this, so it cannot be removed here.",
    select_help: "Click a file or a folder to see more. Double-click a folder to open it.",
    sure: "Move to the Recycle Bin?",
    sure_help: "You can bring it back from there. The space becomes free after the Recycle Bin is \
        emptied.",
    programs_help: "This belongs to a program, and the program may stop working. Remove programs in \
        the settings of Windows instead.",
    cancel: "Cancel",
    moving: "Moving to the Recycle Bin…",
    moved: "Moved to the Recycle Bin",
    open_bin: "Open Recycle Bin",
    not_moved: "Nothing was removed. The file may be in use or too large for the Recycle Bin.",
    not_shown: "Explorer could not find it. Scan again to see what is there now.",
    not_scanned: "Could not look into this folder",
    no_graphics: "Could not open the window. Sizeling needs a graphics card with OpenGL; updating \
        its driver may help.",
};

static RUSSIAN: Text = Text {
    language: Language::Ru,
    units: ["Б", "КБ", "МБ", "ГБ", "ТБ"],
    kinds: [
        "Видео",
        "Картинки",
        "Звук",
        "Документы",
        "Архивы",
        "Программы",
        "Другое",
    ],
    question: "Чем занято место?",
    local_disk: "Локальный диск",
    removable_disk: "Съёмный диск",
    choose_folder: "Выбрать папку…",
    drop_folder: "или перетащи папку сюда",
    scanning: "Просматриваю",
    stop: "Остановить",
    back: "Диски",
    up: "Вверх",
    again: "Обновить",
    contents: "Папки",
    large_files: "Большие файлы",
    nothing: "Здесь пусто",
    rest: "Скрыто системой",
    rest_help: "Это место занимают папки, в которые Windows не пускает программы, точки \
        восстановления и сам диск.",
    locked: "Папка закрыта",
    open: "Открыть",
    show: "Показать в Проводнике",
    recycle: "Удалить в Корзину",
    protected: "Это нужно Windows или учётной записи, поэтому удалить нельзя.",
    select_help: "Щёлкни по файлу или папке, чтобы узнать больше. Двойной щелчок открывает папку.",
    sure: "Удалить в Корзину?",
    sure_help: "Из Корзины это можно вернуть. Место освободится, когда Корзина будет очищена.",
    programs_help: "Это относится к программе, и она может перестать работать. Программы лучше \
        удалять в параметрах Windows.",
    cancel: "Отмена",
    moving: "Удаляю в Корзину…",
    moved: "Удалено в Корзину",
    open_bin: "Открыть Корзину",
    not_moved: "Ничего не удалено. Возможно, файл занят или слишком велик для Корзины.",
    not_shown: "Проводник этого не нашёл. Нажми «Обновить», чтобы увидеть, что есть сейчас.",
    not_scanned: "Не удалось открыть эту папку",
    no_graphics: "Не удалось открыть окно. Для Sizeling нужна видеокарта с OpenGL; может помочь \
        обновление её драйвера.",
};

/// The texts of the chosen language, or of the language of the system.
pub fn text(language: Option<Language>) -> &'static Text {
    let russian = match language {
        Some(language) => language == Language::Ru,
        None => system::regional_format().is_some_and(|name| name.starts_with("ru")),
    };
    if russian { &RUSSIAN } else { &ENGLISH }
}

impl Text {
    pub fn kind(&self, kind: Kind) -> &'static str {
        self.kinds[kind as usize]
    }

    /// For example "1.5 GB", counted in the same way as Explorer does.
    pub fn size(&self, bytes: u64) -> String {
        let mut unit = 0;
        let mut size = bytes as f64;
        // 1000 KB would be longer than 0.98 MB.
        while size >= 999.5 && unit + 1 < self.units.len() {
            size /= 1024.0;
            unit += 1;
        }
        let digits = match size {
            _ if unit == 0 => 0,
            ..9.995 => 2,
            ..99.95 => 1,
            _ => 0,
        };
        let number = self.decimal(format!("{size:.digits$}"));
        format!("{number} {}", self.units[unit])
    }

    fn decimal(&self, number: String) -> String {
        match self.language {
            Language::En => number,
            Language::Ru => number.replace('.', ","),
        }
    }

    /// For example "12.5%".
    pub fn share(&self, part: u64, all: u64) -> String {
        if all == 0 {
            return String::new();
        }
        let share = part as f64 / all as f64 * 100.0;
        if share > 0.0 && share < 0.1 {
            return self.decimal("< 0.1%".to_owned());
        }
        self.decimal(format!("{share:.1}%"))
    }

    /// For example "1 234 files".
    pub fn files(&self, count: u64) -> String {
        let digits = count.to_string();
        let mut number = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                // This space does not break a line.
                number.push('\u{a0}');
            }
            number.push(digit);
        }
        let word = match self.language {
            Language::En if count == 1 => "file",
            Language::En => "files",
            Language::Ru => match (count % 10, count % 100) {
                (_, 11..=14) => "файлов",
                (1, _) => "файл",
                (2..=4, _) => "файла",
                _ => "файлов",
            },
        };
        format!("{number} {word}")
    }

    pub fn space(&self, free: u64, total: u64) -> String {
        let (free, total) = (self.size(free), self.size(total));
        match self.language {
            Language::En => format!("{free} free of {total}"),
            Language::Ru => format!("свободно {free} из {total}"),
        }
    }

    pub fn locked_folders(&self, count: u64) -> String {
        match self.language {
            Language::En => format!("{count} locked folders were skipped"),
            Language::Ru => format!("Пропущено закрытых папок: {count}"),
        }
    }

    pub fn date(&self, time: i64) -> Option<String> {
        let (year, month, day) = system::date(time)?;
        Some(match self.language {
            Language::En => format!("changed {year}-{month:02}-{day:02}"),
            Language::Ru => format!("изменено {day:02}.{month:02}.{year}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_sizes() {
        let sizes = [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "0.98 KB"),
            (1536, "1.50 KB"),
            (10_239, "10.0 KB"),
            (1_073_741_824, "1.00 GB"),
            (134_000_000_000, "125 GB"),
            (5_000_000_000_000_000, "4547 TB"),
        ];
        for (bytes, text) in sizes {
            assert_eq!(ENGLISH.size(bytes), text);
        }
        assert_eq!(RUSSIAN.size(1536), "1,50 КБ");
    }

    #[test]
    fn writes_numbers_of_files() {
        let russian = |count| RUSSIAN.files(count).replace('\u{a0}', " ");
        assert_eq!(russian(1), "1 файл");
        assert_eq!(russian(23), "23 файла");
        assert_eq!(russian(112), "112 файлов");
        assert_eq!(russian(1_234_561), "1 234 561 файл");
        assert_eq!(ENGLISH.files(1), "1 file");
        assert_eq!(ENGLISH.files(0), "0 files");
    }

    #[test]
    fn writes_shares() {
        assert_eq!(ENGLISH.share(1, 8), "12.5%");
        assert_eq!(RUSSIAN.share(1, 8), "12,5%");
        assert_eq!(ENGLISH.share(1, 1_000_000), "< 0.1%");
        assert_eq!(ENGLISH.share(0, 5), "0.0%");
        assert_eq!(ENGLISH.share(0, 0), "");
    }
}
