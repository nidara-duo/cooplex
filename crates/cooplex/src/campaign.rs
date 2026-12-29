//! Кампания: пять глав по десять уровней.

use cooplex_core::Level;

pub struct Chapter {
    pub name: &'static str,
    pub about: &'static str,
    /// Названия и описания для классического стиля WinPlex HD.
    pub wp_name: &'static str,
    pub wp_about: &'static str,
    /// Оттенки задней стенки и снега (для пасхалки «Режим барсука»).
    pub wall: [f32; 3],
    pub snow: [f32; 3],
}

pub const CHAPTERS: [Chapter; 5] = [
    Chapter {
        name: "Опушка",
        about: "Учимся копать и беречь макушку",
        wp_name: "Разминка",
        wp_about: "Собираем инфотроны и аккуратно двигаем шары",
        wall: [0.78, 0.86, 1.0],
        snow: [0.86, 0.92, 1.0],
    },
    Chapter {
        name: "Мамин погреб",
        about: "Ключи, замки и хлопушки",
        wp_name: "Ключи и дискеты",
        wp_about: "Красные дискеты, ключи и бронированные двери",
        wall: [1.0, 0.74, 0.62],
        snow: [0.98, 0.91, 0.86],
    },
    Chapter {
        name: "Ледяные гроты",
        about: "Колючки, лёд и воздушные шарики",
        wp_name: "Микросхемы и враги",
        wp_about: "Сник-Снаки, скользкие RAM-чипы и антиграв-шары",
        wall: [0.55, 0.9, 1.0],
        snow: [0.76, 0.94, 1.0],
    },
    Chapter {
        name: "Старый лес",
        about: "Лазы, Огоньки и тяжёлые плиты",
        wp_name: "Телепорты и плиты",
        wp_about: "Парные телепорты, Электроны и лазерные решётки",
        wall: [0.66, 0.92, 0.72],
        snow: [0.86, 0.96, 0.9],
    },
    Chapter {
        name: "Новогодняя ночь",
        about: "Всё сразу — и домой, к ёлке",
        wp_name: "Большой финал",
        wp_about: "Все механики вместе — к главной победе!",
        wall: [0.86, 0.66, 1.0],
        snow: [0.9, 0.87, 1.0],
    },
];

/// Адаптирует подсказку или название уровня к классическому стилю WinPlex (в режиме барсука остаётся оригинал).
pub fn adapt_text(text: &str, badger: bool) -> String {
    if badger || text.is_empty() {
        return text.to_string();
    }
    let mut s = text.to_string();
    for (from, to) in [
        ("Колючка ходит вдоль стенки. Не трогай её — или урони на неё валун.", "Сник-Снак ходит вдоль стенки. Не трогай его — или урони на него шар."),
        ("Колючка-недотрога", "Сник-Снак"),
        ("Первые мандарины", "Первые инфотроны"),
        ("Снежные ходы", "Зелёные ходы"),
        ("Осторожно, валуны", "Осторожно, шары"),
        ("Подвинься, камень", "Подвинься, шар"),
        ("Дотянись лапой", "Взять с места"),
        ("мандарины", "инфотроны"),
        ("мандаринов", "инфотронов"),
        ("мандарин", "инфотрон"),
        ("Мандарины", "Инфотроны"),
        ("валуны", "шары"),
        ("валунов", "шаров"),
        ("валуном", "шаром"),
        ("валун", "шар"),
        ("Валуны", "Шары"),
        ("Валун", "Шар"),
        ("копать снег", "есть зелёнку"),
        ("снег", "зелёнку"),
        ("к двери", "к выходу"),
        ("Колючка", "Сник-Снак"),
        ("колючка", "Сник-Снак"),
        ("Колючку", "Сник-Снака"),
        ("колючку", "Сник-Снака"),
        ("Огонёк", "Электрон"),
        ("огонёк", "Электрон"),
        ("Огонька", "Электрона"),
        ("огонька", "Электрона"),
        ("хлопушку", "красную дискету"),
        ("хлопушка", "красная дискета"),
        ("хлопушкой", "красной дискетой"),
        ("Хлопушка", "Красная дискета"),
        ("бревно", "жёлтый блок"),
        ("Бревно", "Жёлтый блок"),
        ("брёвна", "жёлтые блоки"),
        ("лёд", "микросхема RAM"),
        ("Лёд", "Микросхема RAM"),
        ("льду", "микросхеме RAM"),
        ("льда", "микросхемы RAM"),
        ("Лазы", "Телепорты"),
        ("лазы", "телепорты"),
        ("лаз", "телепорт"),
        ("воздушный шарик", "антиграв-шар"),
        ("Воздушный шарик", "Антиграв-шар"),
        ("шарик", "антиграв-шар"),
        ("Шарик", "Антиграв-шар"),
        ("подарок", "золотой бонус"),
        ("Подарок", "Золотой бонус"),
        ("барсуки", "колобки"),
        ("лапой", "с места"),
    ] {
        s = s.replace(from, to);
    }
    s
}

const TEXT: [&str; 50] = [
    include_str!("../../cooplex-core/levels/01.txt"),
    include_str!("../../cooplex-core/levels/02.txt"),
    include_str!("../../cooplex-core/levels/03.txt"),
    include_str!("../../cooplex-core/levels/04.txt"),
    include_str!("../../cooplex-core/levels/05.txt"),
    include_str!("../../cooplex-core/levels/06.txt"),
    include_str!("../../cooplex-core/levels/07.txt"),
    include_str!("../../cooplex-core/levels/08.txt"),
    include_str!("../../cooplex-core/levels/09.txt"),
    include_str!("../../cooplex-core/levels/10.txt"),
    include_str!("../../cooplex-core/levels/11.txt"),
    include_str!("../../cooplex-core/levels/12.txt"),
    include_str!("../../cooplex-core/levels/13.txt"),
    include_str!("../../cooplex-core/levels/14.txt"),
    include_str!("../../cooplex-core/levels/15.txt"),
    include_str!("../../cooplex-core/levels/16.txt"),
    include_str!("../../cooplex-core/levels/17.txt"),
    include_str!("../../cooplex-core/levels/18.txt"),
    include_str!("../../cooplex-core/levels/19.txt"),
    include_str!("../../cooplex-core/levels/20.txt"),
    include_str!("../../cooplex-core/levels/21.txt"),
    include_str!("../../cooplex-core/levels/22.txt"),
    include_str!("../../cooplex-core/levels/23.txt"),
    include_str!("../../cooplex-core/levels/24.txt"),
    include_str!("../../cooplex-core/levels/25.txt"),
    include_str!("../../cooplex-core/levels/26.txt"),
    include_str!("../../cooplex-core/levels/27.txt"),
    include_str!("../../cooplex-core/levels/28.txt"),
    include_str!("../../cooplex-core/levels/29.txt"),
    include_str!("../../cooplex-core/levels/30.txt"),
    include_str!("../../cooplex-core/levels/31.txt"),
    include_str!("../../cooplex-core/levels/32.txt"),
    include_str!("../../cooplex-core/levels/33.txt"),
    include_str!("../../cooplex-core/levels/34.txt"),
    include_str!("../../cooplex-core/levels/35.txt"),
    include_str!("../../cooplex-core/levels/36.txt"),
    include_str!("../../cooplex-core/levels/37.txt"),
    include_str!("../../cooplex-core/levels/38.txt"),
    include_str!("../../cooplex-core/levels/39.txt"),
    include_str!("../../cooplex-core/levels/40.txt"),
    include_str!("../../cooplex-core/levels/41.txt"),
    include_str!("../../cooplex-core/levels/42.txt"),
    include_str!("../../cooplex-core/levels/43.txt"),
    include_str!("../../cooplex-core/levels/44.txt"),
    include_str!("../../cooplex-core/levels/45.txt"),
    include_str!("../../cooplex-core/levels/46.txt"),
    include_str!("../../cooplex-core/levels/47.txt"),
    include_str!("../../cooplex-core/levels/48.txt"),
    include_str!("../../cooplex-core/levels/49.txt"),
    include_str!("../../cooplex-core/levels/50.txt"),
];

pub fn level(n: usize) -> Level {
    Level::parse(TEXT[n]).expect("вшитый уровень проверен тестом")
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_embedded_levels_parse() {
        for n in 0..50 {
            let l = super::level(n);
            assert!(!l.name.is_empty() && l.need > 0, "{n}");
        }
    }
}