//! Кампания: пять глав по десять уровней.

use cooplex_core::Level;

pub struct Chapter {
    pub name: &'static str,
    pub about: &'static str,
}

pub const CHAPTERS: [Chapter; 5] = [
    Chapter {
        name: "Разминка",
        about: "Собираем инфотроны и аккуратно двигаем шары",
    },
    Chapter {
        name: "Ключи и дискеты",
        about: "Красные дискеты, ключи и бронированные двери",
    },
    Chapter {
        name: "Микросхемы и враги",
        about: "Сник-Снаки, скользкие RAM-чипы и антиграв-шары",
    },
    Chapter {
        name: "Телепорты и плиты",
        about: "Парные телепорты, Электроны и лазерные решётки",
    },
    Chapter {
        name: "Большой финал",
        about: "Все механики вместе — к главной победе!",
    },
];

/// Приводит названия и подсказки уровней кампании к терминологии Cooplex.
pub fn adapt_text(text: &str) -> String {
    if text.is_empty() {
        return String::new();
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