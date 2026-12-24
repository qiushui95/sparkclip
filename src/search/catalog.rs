use crate::config::Language;
use crate::search::fuzzy::normalize;

#[derive(Debug, Clone)]
pub struct GlyphItem {
    pub glyph: &'static str,
    pub category: &'static str,
    pub uk: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
    pub aliases: &'static str,
    pub flag_iso: Option<&'static str>,
}

impl GlyphItem {
    pub fn name(&self, lang: Language) -> &'static str {
        match lang {
            Language::Uk => self.uk,
            Language::En => self.en,
            Language::Zh => self.zh,
        }
    }

    pub fn is_kaomoji(&self) -> bool {
        self.category == "kaomoji"
    }

    pub fn unicode_label(&self, lang: Language) -> String {
        if self.is_kaomoji() {
            return match lang {
                Language::Uk => "Каомодзі".to_string(),
                Language::En => "Kaomoji".to_string(),
                Language::Zh => "颜文字".to_string(),
            };
        }
        self.glyph
            .chars()
            .filter(|&c| c != '\u{fe0f}')
            .map(|c| format!("U+{:04X}", c as u32))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn matches(
        &self,
        normalized_query: &str,
        group_uk: &str,
        group_en: &str,
        group_zh: &str,
    ) -> bool {
        if normalized_query.is_empty() {
            return true;
        }
        let haystack = normalize(&format!(
            "{} {} {} {} {} {} {} {}",
            self.glyph, self.uk, self.en, self.zh, self.aliases, group_uk, group_en, group_zh
        ));
        normalized_query
            .split_whitespace()
            .all(|term| haystack.contains(term))
    }
}

#[derive(Debug, Clone)]
pub struct GlyphGroup {
    pub icon: &'static str,
    pub uk: &'static str,
    pub en: &'static str,
    pub zh: &'static str,
    pub items: &'static [GlyphItem],
}

impl GlyphGroup {
    pub fn title(&self, lang: Language) -> &'static str {
        match lang {
            Language::Uk => self.uk,
            Language::En => self.en,
            Language::Zh => self.zh,
        }
    }
}

macro_rules! g {
    ($glyph:expr, $cat:expr, $uk:expr, $en:expr, $zh:expr, $aliases:expr) => {
        GlyphItem {
            glyph: $glyph,
            category: $cat,
            uk: $uk,
            en: $en,
            zh: $zh,
            aliases: $aliases,
            flag_iso: None,
        }
    };
    ($glyph:expr, $cat:expr, $uk:expr, $en:expr, $zh:expr, $aliases:expr, $iso:expr) => {
        GlyphItem {
            glyph: $glyph,
            category: $cat,
            uk: $uk,
            en: $en,
            zh: $zh,
            aliases: $aliases,
            flag_iso: Some($iso),
        }
    };
}

static EMOJI_SMILE: &[GlyphItem] = &[
    g!("😀", "smile", "Усмішка", "Grinning face", "笑脸", "усміхнений smile щастя 开心 微笑 哈哈"),
    g!("😃", "smile", "Радість", "Happy face", "大笑", "joy 开心 高兴 哈哈"),
    g!("😄", "smile", "Широка усмішка", "Big smile", "咧嘴大笑", "радість 开心 快乐 哈哈"),
    g!("😁", "smile", "Сяюча усмішка", "Beaming face", "露齿笑", "grin 嘻嘻 开心 呲牙"),
    g!("😆", "smile", "Регіт", "Laughing", "眯眼大笑", "сміх 哈哈 爆笑 爽朗"),
    g!("😅", "smile", "Усмішка з краплею поту", "Grinning face with sweat", "苦笑", "汗 尴尬 擦汗 笑哭不得"),
    g!("🤣", "smile", "Качаюся від сміху", "Rolling on the floor laughing", "笑得满地打滚", "rofl лол 哈哈 笑死 爆笑 狂笑"),
    g!("😂", "smile", "Сльози радості", "Tears of joy", "笑哭", "haha lol сміх 哈哈 笑死 喜极而泣 泪奔 搞笑"),
    g!("🙂", "smile", "Легка усмішка", "Slightly smiling face", "微笑", "посмішка 礼貌 呵呵"),
    g!("🙃", "smile", "Догори дриґом", "Upside-down face", "倒脸微笑", "无语 呵呵 倒立"),
    g!("😉", "smile", "Підморгування", "Wink", "眨眼", "підморгнути 抛媚眼 挤眼 懂的"),
    g!("😊", "smile", "Зніяковіла усмішка", "Smiling eyes", "害羞微笑", "blush 脸红 开心 腼腆"),
    g!("😇", "smile", "Янгол", "Angel", "天使", "halo 光环 善良 乖巧"),
    g!("🥰", "smile", "Закохане обличчя", "Smiling face with hearts", "满眼爱心", "любов love 喜爱 恋爱 幸福 贴贴"),
    g!("😍", "smile", "Закохані очі", "Heart eyes", "花痴", "кохання 爱心眼 喜欢 迷恋"),
    g!("🤩", "smile", "У захваті", "Star-struck", "星星眼", "崇拜 惊艳 哇塞 追星"),
    g!("😘", "smile", "Повітряний поцілунок", "Blowing a kiss", "飞吻", "么么哒 亲亲 爱"),
    g!("😗", "smile", "Поцілунок", "Kiss", "亲吻", "亲亲 嘟嘴"),
    g!("☺️", "smile", "Щасливе обличчя", "Smiling face", "害羞笑脸", "温暖 开心 微笑"),
    g!("😚", "smile", "Поцілунок із заплющеними очима", "Kiss with closed eyes", "闭眼亲吻", "亲亲 害羞 么么哒"),
    g!("😋", "smile", "Смакота", "Yummy", "馋嘴", "好吃 美味 舔舌头 开心"),
    g!("😛", "smile", "Показує язика", "Face with tongue", "吐舌", "调皮 略略略"),
    g!("😜", "smile", "Пустотливе обличчя", "Winking face with tongue", "眨眼吐舌", "调皮 搞怪 俏皮"),
    g!("🤪", "smile", "Кумедне обличчя", "Zany face", "滑稽", "搞怪 沙雕 疯狂"),
    g!("🤗", "smile", "Обійми", "Hug", "拥抱", "抱抱 欢迎 温暖"),
    g!("🤭", "smile", "Прикритий рот", "Hand over mouth", "捂嘴笑", "偷笑 哎呀 吃瓜"),
    g!("🤫", "smile", "Тиша", "Shushing face", "嘘", "安静 保密 别说话"),
    g!("🤔", "smile", "Роздуми", "Thinking", "思考", "думка думаю хм 沉思 想想 疑惑 嗯"),
    g!("🤐", "smile", "Рот на замку", "Zipper-mouth face", "闭嘴", "拉链嘴 保密 沉默"),
    g!("🤨", "smile", "Скепсис", "Raised eyebrow", "挑眉", "怀疑 质疑 纳闷"),
    g!("😐", "smile", "Байдуже обличчя", "Neutral face", "面无表情", "无语 冷漠 淡定"),
    g!("😶", "smile", "Без слів", "Speechless", "沉默", "无言 没话可说 闭嘴"),
    g!("🙄", "smile", "Закочені очі", "Rolling eyes", "翻白眼", "无语 嫌弃 切"),
    g!("😏", "smile", "Хитра усмішка", "Smirk", "得意", "坏笑 奸笑 哼"),
    g!("😴", "smile", "Сон", "Sleeping", "睡觉", "спати 困 晚安 打呼噜"),
    g!("😷", "smile", "Медична маска", "Medical mask", "戴口罩", "生病 感冒 防护"),
    g!("🥳", "smile", "Свято", "Party face", "庆祝", "派对 生日 开心 撒花"),
    g!("😎", "smile", "У сонцезахисних окулярах", "Sunglasses", "墨镜酷", "cool круто 酷 帅 潇洒"),
    g!("🤓", "smile", "В окулярах", "Nerd", "书呆子", "眼镜 学霸 极客"),
    g!("🧐", "smile", "Монокль", "Monocle", "单片眼镜", "审视 观察 侦探 研究"),
    g!("😮", "smile", "Здивування", "Surprise", "惊讶", "吃惊 哇 震惊"),
    g!("😳", "smile", "Зніяковіння", "Flushed", "脸红尴尬", "害羞 社死 愣住"),
    g!("🥺", "smile", "Благаю", "Pleading face", "恳求", "求求 可怜 委屈 星星眼"),
    g!("😢", "smile", "Сльоза", "Crying", "流泪", "плач сум 难过 哭 伤心"),
    g!("😭", "smile", "Ридання", "Sobbing", "大哭", "сльози 痛哭 泪崩 呜呜 破防"),
    g!("😱", "smile", "Крик", "Screaming", "惊恐", "吓死 尖叫 震惊 害怕"),
    g!("😡", "smile", "Злість", "Angry", "愤怒", "生气 发火 气死了"),
    g!("🤯", "smile", "Вибух мозку", "Mind blown", "脑洞大开", "爆炸 震惊 裂开 离谱"),
];

static EMOJI_HAND: &[GlyphItem] = &[
    g!("👋", "hand", "Помах рукою", "Waving hand", "挥手", "hi привіт 你好 再见 拜拜 嗨"),
    g!("🤚", "hand", "Піднята долоня", "Raised back of hand", "举起手背", "停 举手 嗨"),
    g!("✋", "hand", "Піднята рука", "Raised hand", "举手", "停 击掌 举起手"),
    g!("👌", "hand", "Усе гаразд", "OK hand", "OK 手势", "ok 好的 没问题 可以"),
    g!("🤌", "hand", "Зведені пальці", "Pinched fingers", "捏手指", "什么 意大利手势 一点点"),
    g!("✌️", "hand", "Перемога", "Victory", "胜利", "peace мир 耶 剪刀手 和平"),
    g!("🤞", "hand", "Схрещені пальці", "Fingers crossed", "祈祷好运", "手指交叉 许愿 祝好运"),
    g!("🤟", "hand", "Люблю тебе", "Love-you gesture", "爱你手势", "比心 摇滚 爱你"),
    g!("🤘", "hand", "Рок", "Sign of the horns", "摇滚", "rock 金属 嗨起来"),
    g!("🤙", "hand", "Подзвони", "Call me", "打电话", "六六六 666 联系"),
    g!("👈", "hand", "Указівний палець ліворуч", "Pointing left", "向左指", "左边 指向左"),
    g!("👉", "hand", "Указівний палець праворуч", "Pointing right", "向右指", "右边 指向右"),
    g!("👆", "hand", "Указівний палець угору", "Pointing up", "向上指", "上面 指向顶"),
    g!("👇", "hand", "Указівний палець униз", "Pointing down", "向下指", "下面 指向底"),
    g!("👍", "hand", "Палець угору", "Thumbs up", "点赞", "лайк like добре 赞 好 棒 厉害 牛"),
    g!("👎", "hand", "Палець униз", "Thumbs down", "点踩", "dislike 踩 差评 不行"),
    g!("👏", "hand", "Оплески", "Clapping hands", "鼓掌", "拍手 厉害 恭喜"),
    g!("🙌", "hand", "Підняті руки", "Raising hands", "举双手", "欢呼 万岁 太棒了"),
    g!("🤝", "hand", "Рукостискання", "Handshake", "握手", "合作 成交 友好"),
    g!("🙏", "hand", "Складені долоні", "Folded hands", "双手合十", "дякую please thanks молитва 谢谢 拜托 感谢 祈祷 感恩"),
    g!("💪", "hand", "Біцепс", "Flexed biceps", "加油", "сила strong 强壮 肌肉 力量 冲"),
    g!("👀", "hand", "Очі", "Eyes", "偷看", "眼睛 看 围观 吃瓜 盯"),
    g!("🧑‍💻", "hand", "Розробник", "Technologist", "程序员", "програміст developer 开发者 码农 敲代码 技术"),
    g!("🤷", "hand", "Знизування плечима", "Shrug", "摊手", "无奈 没办法 耸肩 不知道"),
];

static EMOJI_LEAF: &[GlyphItem] = &[
    g!("🐶", "leaf", "Собака", "Dog", "小狗", "狗 汪星人 宠物"),
    g!("🐱", "leaf", "Кіт", "Cat", "小猫", "кішка 猫 喵星人 宠物"),
    g!("🐭", "leaf", "Миша", "Mouse", "小老鼠", "老鼠 鼠"),
    g!("🐰", "leaf", "Кролик", "Rabbit", "小兔子", "兔子 兔"),
    g!("🦊", "leaf", "Лисиця", "Fox", "狐狸", "小狐狸"),
    g!("🐻", "leaf", "Ведмідь", "Bear", "小熊", "熊 狗熊"),
    g!("🐼", "leaf", "Панда", "Panda", "熊猫", "大熊猫 国宝"),
    g!("🐨", "leaf", "Коала", "Koala", "考拉", "树袋熊"),
    g!("🐯", "leaf", "Тигр", "Tiger", "老虎", "虎"),
    g!("🦁", "leaf", "Лев", "Lion", "狮子", "狮"),
    g!("🐮", "leaf", "Корова", "Cow", "奶牛", "牛 小牛"),
    g!("🐷", "leaf", "Порося", "Pig", "小猪", "猪 猪头"),
    g!("🐸", "leaf", "Жаба", "Frog", "青蛙", "蛙"),
    g!("🐵", "leaf", "Мавпа", "Monkey", "猴子", "猴"),
    g!("🐧", "leaf", "Пінгвін", "Penguin", "企鹅", "鹅"),
    g!("🦉", "leaf", "Сова", "Owl", "猫头鹰", "熬夜 夜猫子"),
    g!("🦋", "leaf", "Метелик", "Butterfly", "蝴蝶", "昆虫"),
    g!("🐝", "leaf", "Бджола", "Bee", "蜜蜂", "蜂"),
    g!("🐬", "leaf", "Дельфін", "Dolphin", "海豚", "海洋"),
    g!("🌿", "leaf", "Гілочка", "Herb", "绿叶", "草本 植物 树叶"),
    g!("🌱", "leaf", "Паросток", "Seedling", "幼苗", "发芽 成长 嫩芽"),
    g!("🍀", "leaf", "Конюшина", "Clover", "四叶草", "幸运 运气"),
    g!("🌻", "leaf", "Соняшник", "Sunflower", "向日葵", "太阳花 花"),
    g!("🌷", "leaf", "Тюльпан", "Tulip", "郁金香", "花 鲜花"),
    g!("☀️", "leaf", "Сонце", "Sun", "太阳", "晴天 阳光 天气"),
    g!("🌙", "leaf", "Місяць", "Moon", "月亮", "弯月 夜晚 晚安"),
    g!("⭐", "leaf", "Зірка", "Star", "星星", "五角星 收藏 评分"),
    g!("🌈", "leaf", "Веселка", "Rainbow", "彩虹", "七彩 天气"),
    g!("⚡", "leaf", "Блискавка", "Lightning", "闪电", "енергія zap spark 电力 能量 快速 雷电"),
    g!("❄️", "leaf", "Сніжинка", "Snowflake", "雪花", "下雪 冬天 冷 冰"),
    g!("🔥", "leaf", "Вогонь", "Fire", "火焰", "полум’я гаряче flame hot 火 热门 爆火 燃"),
    g!("🌊", "leaf", "Хвиля", "Wave", "海浪", "波浪 大海 水"),
];

static EMOJI_APPLE: &[GlyphItem] = &[
    g!("🍏", "apple", "Зелене яблуко", "Green apple", "青苹果", "水果 苹果"),
    g!("🍎", "apple", "Яблуко", "Apple", "红苹果", "水果 苹果"),
    g!("🍐", "apple", "Груша", "Pear", "梨", "水果 梨子"),
    g!("🍊", "apple", "Апельсин", "Orange", "橘子", "橙子 柑橘 水果"),
    g!("🍋", "apple", "Лимон", "Lemon", "柠檬", "酸 水果"),
    g!("🍌", "apple", "Банан", "Banana", "香蕉", "水果"),
    g!("🍉", "apple", "Кавун", "Watermelon", "西瓜", "吃瓜 夏天 水果"),
    g!("🍇", "apple", "Виноград", "Grapes", "葡萄", "水果"),
    g!("🍓", "apple", "Полуниця", "Strawberry", "草莓", "水果"),
    g!("🍒", "apple", "Вишні", "Cherries", "樱桃", "车厘子 水果"),
    g!("🥑", "apple", "Авокадо", "Avocado", "牛油果", "鳄梨 水果"),
    g!("🥐", "apple", "Круасан", "Croissant", "牛角包", "可颂 面包 早餐"),
    g!("🍔", "apple", "Бургер", "Burger", "汉堡", "快餐 汉堡包"),
    g!("🍕", "apple", "Піца", "Pizza", "披萨", "比萨 快餐"),
    g!("🍣", "apple", "Суші", "Sushi", "寿司", "日料"),
    g!("🍜", "apple", "Локшина", "Noodles", "拉面", "面条 汤面 吃面"),
    g!("🍰", "apple", "Торт", "Cake", "蛋糕", "甜点 甜品"),
    g!("🍩", "apple", "Пончик", "Doughnut", "甜甜圈", "甜点 甜品"),
    g!("🍫", "apple", "Шоколад", "Chocolate", "巧克力", "零食 甜品"),
    g!("☕", "apple", "Кава", "Coffee", "咖啡", "чашка 热饮 提神 拿铁"),
    g!("🍵", "apple", "Чай", "Tea", "绿茶", "茶 抹茶 喝茶"),
    g!("🍷", "apple", "Вино", "Wine", "红酒", "葡萄酒 喝酒"),
    g!("🍺", "apple", "Пиво", "Beer", "啤酒", "干杯 喝酒"),
    g!("🥂", "apple", "Келихи", "Cheers", "碰杯", "干杯 庆祝 香槟"),
];

static EMOJI_CAR: &[GlyphItem] = &[
    g!("🚗", "car", "Автомобіль", "Car", "汽车", "машина 小轿车 开车"),
    g!("🚕", "car", "Таксі", "Taxi", "出租车", "的士 打车"),
    g!("🚌", "car", "Автобус", "Bus", "公交车", "大巴 巴士"),
    g!("🚲", "car", "Велосипед", "Bicycle", "自行车", "单车 骑行"),
    g!("🚆", "car", "Потяг", "Train", "火车", "高铁 动车 列车"),
    g!("✈️", "car", "Літак", "Airplane", "飞机", "航班 出差 旅游"),
    g!("🚀", "car", "Ракета", "Rocket", "火箭", "старт запуск launch 发布 上线 起飞 发射"),
    g!("⛵", "car", "Вітрильник", "Sailboat", "帆船", "航海 船"),
    g!("🏠", "car", "Будинок", "House", "房子", "дім home 家 住宅"),
    g!("🏙️", "car", "Місто", "City", "城市", "都市 高楼 建筑"),
    g!("🏕️", "car", "Намет", "Camping", "露营", "帐篷 户外 野营"),
    g!("🏔️", "car", "Гори", "Mountains", "雪山", "高山 爬山 风景"),
    g!("🏝️", "car", "Острів", "Island", "海岛", "小岛 度假 沙滩"),
    g!("🌍", "car", "Земля", "Globe", "地球", "world світ 世界 全球"),
    g!("🧭", "car", "Компас", "Compass", "指南针", "方向 导航 罗盘"),
    g!("🗺️", "car", "Карта", "Map", "世界地图", "地图 旅行 路线"),
];

static EMOJI_BALL: &[GlyphItem] = &[
    g!("⚽", "ball", "Футбол", "Football", "足球", "运动 踢球"),
    g!("🏀", "ball", "Баскетбол", "Basketball", "篮球", "运动 打球"),
    g!("🎾", "ball", "Теніс", "Tennis", "网球", "运动"),
    g!("🏐", "ball", "Волейбол", "Volleyball", "排球", "运动"),
    g!("🏆", "ball", "Кубок", "Trophy", "奖杯", "冠军 获奖 胜利"),
    g!("🥇", "ball", "Золота медаль", "Gold medal", "金牌", "第一名 冠军 奖牌"),
    g!("🎯", "ball", "Мета", "Target", "靶心", "ціль 目标 命中 精准"),
    g!("🎮", "ball", "Відеоігри", "Games", "游戏手柄", "游戏 电竞 打游戏"),
    g!("🎨", "ball", "Палітра", "Palette", "调色板", "мистецтво art 绘画 设计 艺术"),
    g!("🎵", "ball", "Нота", "Music note", "音符", "音乐 歌曲"),
    g!("🎸", "ball", "Гітара", "Guitar", "吉他", "乐器 摇滚 音乐"),
    g!("🎤", "ball", "Мікрофон", "Microphone", "麦克风", "话筒 唱歌 K歌 语音"),
    g!("🎂", "ball", "День народження", "Birthday cake", "生日蛋糕", "生日快乐 庆祝"),
    g!("🎁", "ball", "Подарунок", "Gift", "礼物", "礼品 惊喜 福利"),
    g!("🎈", "ball", "Повітряна кулька", "Balloon", "气球", "派对 庆祝"),
    g!("🎉", "ball", "Хлопавка", "Party popper", "礼花", "свято вітаю celebrate 庆祝 恭喜 撒花 派对"),
];

static EMOJI_BULB: &[GlyphItem] = &[
    g!("💻", "bulb", "Ноутбук", "Laptop", "笔记本电脑", "комп’ютер computer 电脑 办公 开发"),
    g!("🖥️", "bulb", "Монітор", "Monitor", "台式电脑", "显示器 屏幕 电脑"),
    g!("⌨️", "bulb", "Клавіатура", "Keyboard", "键盘", "打字 输入 外设"),
    g!("📱", "bulb", "Телефон", "Phone", "手机", "智能手机 移动 电话"),
    g!("📷", "bulb", "Фотоапарат", "Camera", "相机", "拍照 摄影 照片"),
    g!("🎧", "bulb", "Навушники", "Headphones", "耳机", "听歌 音乐 耳麦"),
    g!("💡", "bulb", "Лампочка", "Light bulb", "灯泡", "ідея idea 灵感 点子 提示 想法"),
    g!("🔋", "bulb", "Батарея", "Battery", "电池", "电量 充电 能量"),
    g!("🔑", "bulb", "Ключ", "Key", "钥匙", "密码 关键 密钥"),
    g!("🔒", "bulb", "Замок", "Lock", "锁", "锁定 安全 加密 隐私"),
    g!("🔔", "bulb", "Дзвінок", "Bell", "铃铛", "通知 提醒 闹铃 消息"),
    g!("⏰", "bulb", "Будильник", "Alarm clock", "闹钟", "时间 提醒 准时 倒计时"),
    g!("📎", "bulb", "Скріпка", "Paperclip", "回形针", "附件 夹子"),
    g!("📌", "bulb", "Кнопка", "Pushpin", "图钉", "pin закріпити 固定 置顶 标记"),
    g!("📝", "bulb", "Нотатка", "Memo", "备忘录", "笔记 记录 文档 写作"),
    g!("📚", "bulb", "Книги", "Books", "书本", "书籍 学习 阅读 资料"),
    g!("📁", "bulb", "Папка", "Folder", "文件夹", "目录 文件 归档"),
    g!("📋", "bulb", "Буфер", "Clipboard", "剪贴板", "清单 复制 粘贴 列表"),
    g!("📦", "bulb", "Пакунок", "Package", "包裹", "快递 打包 盒子 发布"),
    g!("📈", "bulb", "Графік", "Chart", "折线图", "增长 上涨 数据 趋势 图表"),
    g!("🛠️", "bulb", "Інструменти", "Tools", "工具", "维修 设置 配置 开发 工具箱"),
    g!("🔍", "bulb", "Пошук", "Search", "放大镜", "搜索 查找 检索 查询"),
    g!("📍", "bulb", "Мітка", "Location", "定位", "位置 坐标 地点 打卡"),
    g!("💬", "bulb", "Повідомлення", "Message", "对话气泡", "消息 聊天 评论 沟通"),
];

static EMOJI_HEART: &[GlyphItem] = &[
    g!("❤️", "heart", "Червоне серце", "Red heart", "红心", "кохання любов love 爱心 喜欢 爱"),
    g!("🧡", "heart", "Помаранчеве серце", "Orange heart", "橙心", "爱心 温暖"),
    g!("💛", "heart", "Жовте серце", "Yellow heart", "黄心", "爱心 友谊"),
    g!("💚", "heart", "Зелене серце", "Green heart", "绿心", "爱心 环保"),
    g!("💙", "heart", "Синє серце", "Blue heart", "蓝心", "爱心 信任"),
    g!("💜", "heart", "Фіолетове серце", "Purple heart", "紫心", "爱心"),
    g!("🖤", "heart", "Чорне серце", "Black heart", "黑心", "爱心 暗黑"),
    g!("🤍", "heart", "Біле серце", "White heart", "白心", "爱心 纯洁"),
    g!("💔", "heart", "Розбите серце", "Broken heart", "心碎", "难过 失恋 伤心"),
    g!("💕", "heart", "Два серця", "Two hearts", "两颗心", "爱心 恋爱 甜蜜"),
    g!("✨", "heart", "Іскри", "Sparkles", "闪光", "магія блиск magic 星星 魔法 闪亮 新特性 亮点"),
    g!("💯", "heart", "Сто балів", "Hundred points", "一百分", "满分 完美 100分 非常同意"),
    g!("✅", "heart", "Позначка", "Check mark", "绿色对勾", "галочка готово 对勾 勾选 完成 确认 通过 正确"),
    g!("❌", "heart", "Хрестик", "Cross mark", "红叉", "叉号 错误 取消 失败 禁止"),
    g!("⚠️", "heart", "Увага", "Warning", "警告", "注意 提醒 危险 警示"),
    g!("❓", "heart", "Знак питання", "Question mark", "问号", "疑问 问题 困惑"),
];

static EMOJI_FLAGS: &[GlyphItem] = &[
    g!("🇺🇦", "flag", "Україна", "Ukraine", "乌克兰", "ua укр 乌克兰国旗", "ua"),
    g!("🇪🇺", "flag", "Європейський Союз", "European Union", "欧盟", "eu єс 欧洲联盟", "eu"),
    g!("🇵🇱", "flag", "Польща", "Poland", "波兰", "pl 波兰国旗", "pl"),
    g!("🇬🇧", "flag", "Велика Британія", "United Kingdom", "英国", "gb uk 大不列颠 英国国旗", "gb"),
    g!("🇺🇸", "flag", "США", "United States", "美国", "us usa 美利坚 美国国旗", "us"),
    g!("🇨🇦", "flag", "Канада", "Canada", "加拿大", "ca 枫叶国", "ca"),
    g!("🇯🇵", "flag", "Японія", "Japan", "日本", "jp 日本国旗", "jp"),
    g!("🇩🇪", "flag", "Німеччина", "Germany", "德国", "de 德国国旗", "de"),
    g!("🇫🇷", "flag", "Франція", "France", "法国", "fr 法国国旗", "fr"),
    g!("🇮🇹", "flag", "Італія", "Italy", "意大利", "it 意大利国旗", "it"),
    g!("🇪🇸", "flag", "Іспанія", "Spain", "西班牙", "es 西班牙国旗", "es"),
    g!("🇵🇹", "flag", "Португалія", "Portugal", "葡萄牙", "pt 葡萄牙国旗", "pt"),
    g!("🇦🇺", "flag", "Австралія", "Australia", "澳大利亚", "au 澳洲", "au"),
    g!("🇨🇿", "flag", "Чехія", "Czechia", "捷克", "cz 捷克国旗", "cz"),
    g!("🇱🇹", "flag", "Литва", "Lithuania", "立陶宛", "lt 立陶宛国旗", "lt"),
    g!("🇫🇮", "flag", "Фінляндія", "Finland", "芬兰", "fi 芬兰国旗", "fi"),
];

pub static EMOJI_GROUPS: &[GlyphGroup] = &[
    GlyphGroup { icon: "smile", uk: "Смайли та емоції", en: "Smileys & emotion", zh: "表情与情绪", items: EMOJI_SMILE },
    GlyphGroup { icon: "hand", uk: "Жести й люди", en: "People & gestures", zh: "手势与人物", items: EMOJI_HAND },
    GlyphGroup { icon: "leaf", uk: "Тварини та природа", en: "Animals & nature", zh: "动物与自然", items: EMOJI_LEAF },
    GlyphGroup { icon: "apple", uk: "Їжа та напої", en: "Food & drink", zh: "美食与饮品", items: EMOJI_APPLE },
    GlyphGroup { icon: "car", uk: "Подорожі й місця", en: "Travel & places", zh: "旅行与地点", items: EMOJI_CAR },
    GlyphGroup { icon: "ball", uk: "Заняття й події", en: "Activities", zh: "活动与庆典", items: EMOJI_BALL },
    GlyphGroup { icon: "bulb", uk: "Предмети", en: "Objects", zh: "日常物品", items: EMOJI_BULB },
    GlyphGroup { icon: "heart", uk: "Серця та знаки", en: "Hearts & signs", zh: "爱心与符号", items: EMOJI_HEART },
    GlyphGroup { icon: "flag", uk: "Прапори", en: "Flags", zh: "国家与地区旗帜", items: EMOJI_FLAGS },
];

static SYM_ARROWS: &[GlyphItem] = &[
    g!("→", "arrows", "Стрілка праворуч", "Right arrow", "右箭头", "向右 箭头 指向"),
    g!("←", "arrows", "Стрілка ліворуч", "Left arrow", "左箭头", "向左 箭头 返回"),
    g!("↑", "arrows", "Стрілка вгору", "Up arrow", "上箭头", "向上 箭头 升高"),
    g!("↓", "arrows", "Стрілка вниз", "Down arrow", "下箭头", "向下 箭头 下降"),
    g!("↔", "arrows", "Двобічна стрілка", "Left-right arrow", "左右双向箭头", "双向 水平箭头"),
    g!("↕", "arrows", "Вертикальна стрілка", "Up-down arrow", "上下双向箭头", "双向 垂直箭头"),
    g!("↗", "arrows", "Стрілка вправо вгору", "Up-right arrow", "右上箭头", "斜向 上升 外链"),
    g!("↘", "arrows", "Стрілка вправо вниз", "Down-right arrow", "右下箭头", "斜向 下降"),
    g!("↖", "arrows", "Стрілка вліво вгору", "Up-left arrow", "左上箭头", "斜向"),
    g!("↙", "arrows", "Стрілка вліво вниз", "Down-left arrow", "左下箭头", "斜向"),
    g!("⇒", "arrows", "Подвійна стрілка праворуч", "Right double arrow", "双线右箭头", "推出 蕴含 箭头"),
    g!("⇐", "arrows", "Подвійна стрілка ліворуч", "Left double arrow", "双线左箭头", "双箭头"),
    g!("⇔", "arrows", "Подвійна стрілка", "Double arrow", "双线双向箭头", "等价 充要条件"),
    g!("↩", "arrows", "Повернення", "Return arrow", "回车箭头", "返回 换行 撤销"),
    g!("↪", "arrows", "Перехід", "Hook arrow", "右弯箭头", "跳转 转发"),
    g!("↻", "arrows", "За годинниковою стрілкою", "Clockwise arrow", "顺时针箭头", "刷新 重试 循环 旋转"),
];

static SYM_TYPE: &[GlyphItem] = &[
    g!("—", "type", "Довге тире", "Em dash", "破折号", "长破折号 标点"),
    g!("–", "type", "Коротке тире", "En dash", "短破折号", "连接号 范围"),
    g!("«", "type", "Відкривальні лапки", "Left guillemet", "左双尖引号", "书名号 引号"),
    g!("»", "type", "Закривальні лапки", "Right guillemet", "右双尖引号", "书名号 引号"),
    g!("“", "type", "Ліві лапки", "Left double quote", "左双引号", "引号 标点"),
    g!("”", "type", "Праві лапки", "Right double quote", "右双引号", "引号 标点"),
    g!("„", "type", "Нижні лапки", "Low double quote", "下双引号", "引号"),
    g!("’", "type", "Апостроф", "Apostrophe", "右单引号", "撇号 引号"),
    g!("©", "type", "Авторське право", "Copyright", "版权符号", "版权 copyright"),
    g!("™", "type", "Торговельна марка", "Trademark", "商标符号", "商标 tm"),
    g!("®", "type", "Зареєстрована марка", "Registered", "注册商标", "注册 r"),
    g!("•", "type", "Маркер", "Bullet", "项目符号", "圆点 列表点 黑点"),
    g!("·", "type", "Середня крапка", "Middle dot", "间隔号", "中点 小圆点"),
    g!("…", "type", "Три крапки", "Ellipsis", "省略号", "点点点 三点"),
    g!("§", "type", "Параграф", "Section", "章节号", "节 法律条款"),
    g!("№", "type", "Номер", "Numero", "编号符号", "号码 第几号"),
];

static SYM_DOLLAR: &[GlyphItem] = &[
    g!("₴", "dollar", "Гривня", "Hryvnia", "格里夫纳", "грн uah українська 乌克兰货币"),
    g!("€", "dollar", "Євро", "Euro", "欧元", "eur 欧洲货币"),
    g!("$", "dollar", "Долар", "Dollar", "美元", "usd 美金 刀 钱"),
    g!("£", "dollar", "Фунт", "Pound", "英镑", "gbp 镑"),
    g!("¥", "dollar", "Єна", "Yen", "人民币 / 日元", "jpy cny rmb 元 钱 人民币 日元"),
    g!("₿", "dollar", "Біткоїн", "Bitcoin", "比特币", "btc 加密货币"),
    g!("₹", "dollar", "Рупія", "Rupee", "印度卢比", "inr 卢比"),
    g!("₩", "dollar", "Вона", "Won", "韩元", "krw 韩国货币"),
];

static SYM_MATH: &[GlyphItem] = &[
    g!("±", "math", "Плюс-мінус", "Plus-minus", "正负号", "加减 误差"),
    g!("×", "math", "Множення", "Multiply", "乘号", "乘法 叉"),
    g!("÷", "math", "Ділення", "Divide", "除号", "除法"),
    g!("≈", "math", "Приблизно дорівнює", "Nearly equal", "约等于", "近似 大约"),
    g!("≠", "math", "Не дорівнює", "Not equal", "不等于", "不等"),
    g!("≤", "math", "Менше або дорівнює", "Less than or equal", "小于等于", "不大于"),
    g!("≥", "math", "Більше або дорівнює", "Greater than or equal", "大于等于", "不小于"),
    g!("∞", "math", "Нескінченність", "Infinity", "无穷大", "无限 无限大"),
    g!("√", "math", "Квадратний корінь", "Square root", "平方根", "根号 开方 对勾"),
    g!("π", "math", "Пі", "Pi", "圆周率", "派 3.14"),
    g!("∑", "math", "Сума", "Sum", "求和", "西格玛 总和"),
    g!("°", "math", "Градус", "Degree", "度数", "度 温度 角度"),
    g!("²", "math", "Квадрат", "Squared", "平方", "二次方 上标2"),
    g!("³", "math", "Куб", "Cubed", "立方", "三次方 上标3"),
    g!("½", "math", "Половина", "Half", "二分之一", "一半 0.5"),
    g!("¼", "math", "Чверть", "Quarter", "四分之一", "0.25"),
];

static SYM_STAR: &[GlyphItem] = &[
    g!("✓", "star", "Галочка", "Check mark", "对勾", "позначка 勾选 钩 正确 完成 确认"),
    g!("✕", "star", "Хрестик", "Cross", "叉号", "错误 关闭 取消 删除"),
    g!("★", "star", "Зірка", "Star", "实心星", "星星 五角星 收藏"),
    g!("☆", "star", "Контур зірки", "Outlined star", "空心星", "星星 五角星"),
    g!("⌘", "star", "Команда", "Command", "Command 键", "命令键 mac"),
    g!("⌥", "star", "Опція", "Option", "Option 键", "选项键 alt mac"),
    g!("⇧", "star", "Перемикання", "Shift", "Shift 键", "上档键"),
    g!("⌃", "star", "Керування", "Control", "Control 键", "控制键 ctrl"),
    g!("●", "star", "Коло", "Circle", "实心圆", "圆点 黑点"),
    g!("○", "star", "Контур кола", "Outlined circle", "空心圆", "圆圈 白圈"),
    g!("◆", "star", "Ромб", "Diamond", "实心菱形", "菱形 方块"),
    g!("■", "star", "Квадрат", "Square", "实心方块", "正方形 方框"),
    g!("▲", "star", "Трикутник", "Triangle", "实心三角", "三角形 向上"),
    g!("♥", "star", "Серце", "Heart", "实心爱心", "红心 桃心 爱"),
    g!("☐", "star", "Порожній прапорець", "Checkbox", "未选复选框", "方框 待办 勾选框"),
    g!("☑", "star", "Вибраний прапорець", "Checked box", "已选复选框", "打勾 已完成 对勾"),
];

static SYM_KAOMOJI: &[GlyphItem] = &[
    g!(r"¯\_(ツ)_/¯", "kaomoji", "Знизування плечима", "Shrug", "摊手", "无奈 耸肩 没办法 随便"),
    g!("(╯°□°)╯︵ ┻━┻", "kaomoji", "Перекинути стіл", "Table flip", "掀桌", "翻桌 生气 崩溃"),
    g!("┬─┬ノ( º _ ºノ)", "kaomoji", "Поставити стіл", "Table back", "摆好桌子", "冷静 放回桌子"),
    g!("(づ｡◕‿‿◕｡)づ", "kaomoji", "Обійми", "Hug", "抱抱", "拥抱 贴贴 过来"),
    g!("(⌐■_■)", "kaomoji", "Круто", "Cool", "酷", "墨镜 装酷 帅"),
    g!("(≧▽≦)", "kaomoji", "Захват", "Excited", "超开心", "高兴 兴奋 哈哈"),
    g!("(｡♥‿♥｡)", "kaomoji", "Закоханість", "Love", "花痴", "喜欢 爱心 恋爱"),
    g!("(•‿•)", "kaomoji", "Усмішка", "Smile", "微笑", "开心 笑脸"),
    g!("( ͡° ͜ʖ ͡°)", "kaomoji", "Хитра усмішка", "Lenny face", "滑稽脸", "坏笑 懂的都懂 邪魅"),
    g!("(ง'̀-'́)ง", "kaomoji", "Боротьба", "Fight", "加油打气", "战斗 拼了 冲"),
    g!("(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧", "kaomoji", "Магія", "Magic", "撒花魔法", "魔法 庆祝 闪亮"),
    g!("(╥﹏╥)", "kaomoji", "Сльози", "Crying", "大哭", "流泪 委屈 呜呜"),
    g!("ʕ•ᴥ•ʔ", "kaomoji", "Ведмедик", "Bear", "小熊", "熊 可爱"),
    g!("(=^･ω･^=)", "kaomoji", "Котик", "Cat", "小猫", "猫咪 喵"),
    g!("(￣▽￣)ゞ", "kaomoji", "Вітання", "Salute", "敬礼", "收到 明白 打招呼"),
];

pub static SYMBOL_GROUPS: &[GlyphGroup] = &[
    GlyphGroup { icon: "arrows", uk: "Стрілки", en: "Arrows", zh: "箭头", items: SYM_ARROWS },
    GlyphGroup { icon: "type", uk: "Типографіка", en: "Typography", zh: "排版与标点", items: SYM_TYPE },
    GlyphGroup { icon: "dollar", uk: "Валюти", en: "Currencies", zh: "货币", items: SYM_DOLLAR },
    GlyphGroup { icon: "math", uk: "Математика", en: "Math", zh: "数学符号", items: SYM_MATH },
    GlyphGroup { icon: "star", uk: "Маркери", en: "Marks", zh: "标记与图形", items: SYM_STAR },
    GlyphGroup { icon: "kaomoji", uk: "Каомодзі", en: "Kaomoji", zh: "颜文字", items: SYM_KAOMOJI },
];

pub fn find_glyph(groups: &'static [GlyphGroup], glyph: &str) -> Option<&'static GlyphItem> {
    groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|item| item.glyph == glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trilingual_search_finds_fire_and_hryvnia() {
        let q_uk = normalize("вогонь");
        let q_en = normalize("fire");
        let q_zh = normalize("火焰");
        let fire = find_glyph(EMOJI_GROUPS, "🔥").unwrap();
        assert!(fire.matches(&q_uk, "Тварини та природа", "Animals & nature", "动物与自然"));
        assert!(fire.matches(&q_en, "Тварини та природа", "Animals & nature", "动物与自然"));
        assert!(fire.matches(&q_zh, "Тварини та природа", "Animals & nature", "动物与自然"));

        let q_uah = normalize("грн");
        let uah = find_glyph(SYMBOL_GROUPS, "₴").unwrap();
        assert!(uah.matches(&q_uah, "Валюти", "Currencies", "货币"));
    }

    #[test]
    fn flag_has_iso_code_and_real_unicode() {
        let ua = find_glyph(EMOJI_GROUPS, "🇺🇦").unwrap();
        assert_eq!(ua.flag_iso, Some("ua"));
        assert_eq!(ua.unicode_label(Language::Uk), "U+1F1FA U+1F1E6");
        assert_eq!(ua.unicode_label(Language::Zh), "U+1F1FA U+1F1E6");
    }

    #[test]
    fn all_groups_and_items_have_non_empty_zh() {
        let all_groups = EMOJI_GROUPS.iter().chain(SYMBOL_GROUPS.iter());
        let mut group_count = 0usize;
        let mut item_count = 0usize;

        for group in all_groups {
            group_count += 1;
            assert!(
                !group.title(Language::Zh).trim().is_empty(),
                "group '{}' has empty zh title",
                group.en
            );
            for item in group.items {
                item_count += 1;
                assert!(
                    !item.name(Language::Zh).trim().is_empty(),
                    "glyph '{}' ({}) has empty zh name",
                    item.glyph,
                    item.en
                );
            }
        }

        assert_eq!(group_count, 15);
        assert_eq!(item_count, 303);

        let shrug = find_glyph(SYMBOL_GROUPS, r"¯\_(ツ)_/¯").unwrap();
        assert_eq!(shrug.unicode_label(Language::Zh), "颜文字");
        assert_eq!(shrug.name(Language::Zh), "摊手");
    }

    #[test]
    fn chinese_and_english_queries_match_expected_glyphs() {
        let search = |groups: &'static [GlyphGroup], query: &str| -> Vec<&'static str> {
            let q = normalize(query);
            let q_str = q.as_str();
            groups
                .iter()
                .flat_map(|grp| {
                    grp.items
                        .iter()
                        .filter(move |it| it.matches(q_str, grp.uk, grp.en, grp.zh))
                        .map(|it| it.glyph)
                })
                .collect()
        };

        assert!(search(EMOJI_GROUPS, "笑哭").contains(&"😂"));
        assert!(search(EMOJI_GROUPS, "哈哈").contains(&"😂"));
        assert!(search(EMOJI_GROUPS, "haha").contains(&"😂"));

        assert!(search(EMOJI_GROUPS, "对勾").contains(&"✅"));
        assert!(search(SYMBOL_GROUPS, "对勾").contains(&"✓"));
        assert!(search(SYMBOL_GROUPS, "check mark").contains(&"✓"));

        assert!(search(SYMBOL_GROUPS, "箭头").contains(&"→"));
        assert!(search(SYMBOL_GROUPS, "right arrow").contains(&"→"));

        assert!(search(EMOJI_GROUPS, "摊手").contains(&"🤷"));
        assert!(search(SYMBOL_GROUPS, "摊手").contains(&r"¯\_(ツ)_/¯"));
        assert!(search(SYMBOL_GROUPS, "shrug").contains(&r"¯\_(ツ)_/¯"));

        assert!(search(EMOJI_GROUPS, "动物与自然").contains(&"🐼"));
        assert!(search(SYMBOL_GROUPS, "颜文字").contains(&"(≧▽≦)"));
    }
}
