using System.Globalization;
using System.Text;

namespace SoundWheel.Services;

/// <summary>
/// Picks an emoji for a sound from the words in its name or file name ("cat-laugh-meme" → 🐱).
/// Offline keyword table, Turkish and English. Earlier rules win, so specific ones come first.
/// </summary>
public static class EmojiGuesser
{
    // emoji, keywords. A keyword with a space is a phrase; a single word of 4+ letters also matches
    // longer words that start with it ("kediler", "laughing"). Keywords are written without Turkish letters.
    private static readonly (string Emoji, string[] Keywords)[] Rules =
    {
        // games, apps, memes
        ("📮", W("among us", "amongus", "sus", "impostor", "imposter")),
        ("🎯", W("valorant", "spike", "defuse", "headshot", "ace", "clutch")),
        ("🔫", W("csgo", "cs2", "counter strike", "pubg", "fortnite", "gun", "silah", "shot", "pew")),
        ("⛏️", W("minecraft", "creeper", "steve")),
        ("💬", W("discord", "notification", "nofication", "bildirim", "message", "mesaj", "ping", "teams", "skype")),
        ("📱", W("iphone", "phone", "telefon", "ringtone", "zil sesi", "nokia", "samsung")),
        ("🪟", W("windows", "xp", "error", "hata")),
        ("👽", W("x files", "xfiles", "alien", "uzayli", "ufo")),
        ("🌌", W("galaxy", "galaksi", "space", "uzay", "cosmic")),
        ("🔪", W("dexter", "knife", "bicak", "psycho", "stab")),
        ("😎", W("bad to the bone", "cool", "sunglasses", "deal with it", "sigma", "chad", "gigachad")),
        ("🚨", W("fbi", "police", "polis", "siren", "alarm", "open up", "swat", "cop")),
        ("📯", W("airhorn", "air horn", "horn", "korna", "mlg")),
        ("🥁", W("ba dum", "badum", "rimshot", "drum", "davul", "tss")),
        ("🎻", W("sad violin", "violin", "keman", "sad", "uzgun", "huzun", "aglama")),
        ("🗿", W("moai", "stone", "vine boom", "vineboom")),
        ("💥", W("emotional damage", "damage", "explosion", "patlama", "boom", "bomb", "bomba", "kaboom")),
        ("💀", W("skull", "dead", "death", "olum", "oldu", "rip", "bruh", "dark souls", "you died", "wasted")),
        ("🤡", W("clown", "palyaco", "circus", "sirk", "honk")),
        ("🏆", W("victory", "win", "winner", "kazan", "zafer", "champion", "sampiyon", "level up", "achievement")),
        ("❌", W("wrong", "yanlis", "fail", "buzzer", "incorrect", "nope")),
        ("✅", W("correct", "dogru", "success", "basari", "ding")),
        ("👏", W("applause", "alkis", "clap", "bravo", "tebrik")),
        ("🎉", W("party", "parti", "celebration", "kutlama", "congrat", "yay", "dogum gunu", "birthday")),
        ("👻", W("ghost", "hayalet", "spooky", "boo", "horror", "korku", "jumpscare")),
        ("😱", W("scream", "ciglik", "aaa", "shock", "sok", "wow", "omg", "surprise")),
        ("🤣", W("laugh", "gul", "kahkaha", "haha", "hehe", "lol", "lmao", "funny", "komik")),
        ("😡", W("angry", "kizgin", "sinir", "rage", "ofke", "bagir")),
        ("😭", W("cry", "crying", "agla", "sob")),
        ("🤔", W("hmm", "think", "dusun", "thinking", "question", "soru")),
        ("😴", W("sleep", "uyku", "snore", "horlama", "zzz", "yawn", "esne")),
        ("🤢", W("vomit", "kusma", "disgust", "igrenc", "ew")),
        ("💨", W("fart", "osur", "gaz")),
        ("🙏", W("please", "lutfen", "pray", "dua", "amen", "amin")),
        ("👋", W("hello", "merhaba", "selam", "hi", "hey", "bye", "gorusuruz", "hosgeldin", "welcome")),
        ("🙅", W("no", "hayir", "olmaz", "stop", "dur")),
        ("👍", W("yes", "evet", "ok", "okay", "tamam", "nice", "guzel", "iyi")),
        ("🚪", W("door", "kapi", "knock", "geldiler", "geldi")),
        ("🎬", W("movie", "film", "cinema", "sinema", "netflix", "intro", "outro", "theme song")),
        ("📺", W("tv", "televizyon", "news", "haber", "reklam", "commercial")),
        ("⚽", W("football", "futbol", "soccer", "goal", "gol", "mac", "galatasaray", "fenerbahce", "besiktas")),
        ("🏀", W("basketball", "basketbol", "nba")),
        ("🎮", W("game", "oyun", "gamer", "mario", "nintendo", "playstation", "xbox", "retro", "8bit", "arcade")),
        ("🎌", W("anime", "naruto", "uwu", "kawaii", "senpai", "nya")),
        ("🦸", W("hero", "kahraman", "superman", "batman", "marvel", "avengers")),
        ("🚀", W("rocket", "roket", "launch", "nasa")),
        ("🚗", W("car", "araba", "drift", "engine", "motor", "vroom", "tokyo drift")),
        ("✈️", W("plane", "ucak", "airplane", "jet")),
        ("🚂", W("train", "tren", "choo")),
        ("⚡", W("electric", "elektrik", "zap", "lightning", "simsek", "thunder", "power")),
        ("🔥", W("fire", "ates", "lit", "hot", "sicak", "flame", "yangin")),
        ("❄️", W("cold", "soguk", "ice", "buz", "freeze", "winter", "kis")),
        ("🌧️", W("rain", "yagmur", "storm", "firtina")),
        ("🌊", W("water", "splash", "wave", "dalga", "ocean", "deniz")),
        ("💰", W("money", "para", "cash", "coin", "rich", "zengin", "kaching", "cha ching")),
        ("💋", W("kiss", "opucuk", "muah")),
        ("❤️", W("love", "ask", "sevgi", "heart", "kalp", "romantic", "romantik")),
        ("💔", W("heartbreak", "broken", "kirik")),
        ("⏰", W("clock", "saat", "timer", "time", "zaman", "tick", "countdown", "geri sayim")),
        ("🔔", W("bell", "zil", "chime")),
        ("🍕", W("pizza")),
        ("🍔", W("burger", "hamburger", "food", "yemek", "eat", "hungry", "acikt")),
        ("🍺", W("beer", "bira", "drink", "cheers", "serefe")),
        ("☕", W("coffee", "kahve", "tea", "cay")),
        // animals
        ("🦆", W("duck", "ordek", "quack", "vak")),
        ("🐱", W("cat", "kedi", "meow", "miyav", "kitty")),
        ("🐶", W("dog", "kopek", "woof", "hav", "bark", "puppy")),
        ("🐸", W("frog", "kurbaga", "pepe", "ribbit")),
        ("🐐", W("goat", "keci", "meee")),
        ("🐄", W("cow", "inek", "moo")),
        ("🐷", W("pig", "domuz", "oink")),
        ("🐔", W("chicken", "tavuk", "horoz", "rooster", "cluck")),
        ("🐑", W("sheep", "koyun", "kuzu", "baa")),
        ("🐴", W("horse", "neigh")),
        ("🐵", W("monkey", "maymun", "ape")),
        ("🦁", W("lion", "aslan", "roar", "kukre")),
        ("🐺", W("wolf", "kurt", "howl", "uluma")),
        ("🐍", W("snake", "yilan", "hiss")),
        ("🐝", W("bee", "ari", "buzz")),
        ("🦗", W("cricket", "crickets", "cekirge", "silence", "sessiz")),
        ("🐦", W("bird", "kus", "tweet", "chirp")),
        ("🦅", W("eagle", "kartal")),
        ("🐻", W("bear", "ayi")),
        ("🐭", W("mouse", "fare", "squeak")),
        ("🦖", W("dinosaur", "dinozor", "trex", "jurassic")),
        ("🐳", W("whale", "balina")),
        ("🐟", W("fish", "balik")),
        // people and voice
        ("👶", W("baby", "bebek", "cocuk", "kid")),
        ("👴", W("old man", "dede", "grandpa", "yasli")),
        ("🧙", W("wizard", "buyucu", "magic", "sihir")),
        ("🤖", W("robot", "bot", "ai", "computer", "bilgisayar", "beep", "boop")),
        ("🗣️", W("voice", "ses", "talk", "konus", "speech", "abi", "kanka", "lan", "bro")),
        // music last: many names contain "song" or "music"
        ("🎸", W("guitar", "gitar", "rock", "metal", "riff")),
        ("🎹", W("piano", "piyano")),
        ("🎺", W("trumpet", "trompet", "fanfare")),
        ("🎤", W("sing", "sarki", "karaoke", "rap", "mic", "vocal")),
        ("🎵", W("song", "music", "muzik", "melody", "beat", "remix", "theme", "tune", "jingle")),
    };

    private static string[] W(params string[] keywords) => keywords;

    /// <summary>The emoji for <paramref name="name"/> (a sound name or file path), or null when no word matches.</summary>
    public static string? Guess(string? name)
    {
        if (string.IsNullOrWhiteSpace(name))
            return null;
        var stem = name;
        try
        {
            if (System.IO.Path.HasExtension(name))
                stem = System.IO.Path.GetFileNameWithoutExtension(name);
        }
        catch (ArgumentException)
        {
            // not a path: use as it is
        }

        var tokens = Tokenize(stem);
        if (tokens.Count == 0)
            return null;
        var joined = " " + string.Join(' ', tokens) + " ";

        foreach (var (emoji, keywords) in Rules)
        {
            foreach (var raw in keywords)
            {
                var keyword = Fold(raw);
                if (keyword.Contains(' '))
                {
                    if (joined.Contains(" " + keyword + " ", StringComparison.Ordinal))
                        return emoji;
                }
                else if (tokens.Any(t => t == keyword || (keyword.Length >= 4 && t.StartsWith(keyword, StringComparison.Ordinal))))
                {
                    return emoji;
                }
            }
        }
        return null;
    }

    internal static IEnumerable<string> AllEmojis => Rules.Select(r => r.Emoji).Distinct();

    /// <summary>Returns all emojis whose Turkish or English keywords match <paramref name="query"/>.</summary>
    public static List<string> SearchEmojis(string? query)
    {
        var q = Fold((query ?? string.Empty).Trim());
        if (q.Length == 0)
            return new List<string>();

        var prefixMatches = new List<string>();
        var containsMatches = new List<string>();
        var seen = new HashSet<string>();

        foreach (var (emoji, keywords) in Rules)
        {
            var matchedPrefix = false;
            var matchedContains = false;
            foreach (var raw in keywords)
            {
                var kw = Fold(raw);
                if (kw.StartsWith(q, StringComparison.Ordinal) || (q.Length >= 3 && q.StartsWith(kw, StringComparison.Ordinal)))
                {
                    matchedPrefix = true;
                    break;
                }
                if (kw.Contains(q, StringComparison.Ordinal))
                    matchedContains = true;
            }
            if (matchedPrefix && seen.Add(emoji))
                prefixMatches.Add(emoji);
            else if (matchedContains && seen.Add(emoji))
                containsMatches.Add(emoji);
        }

        prefixMatches.AddRange(containsMatches);
        return prefixMatches;
    }

    /// <summary>Lower-case words, Turkish letters folded to ASCII; camelCase and digits split.</summary>
    private static List<string> Tokenize(string text)
    {
        var words = new List<string>();
        var current = new StringBuilder();
        char prev = '\0';
        foreach (var c in text)
        {
            var boundary = !char.IsLetterOrDigit(c)
                || (char.IsUpper(c) && char.IsLower(prev))
                || (char.IsDigit(c) != char.IsDigit(prev) && current.Length > 0 && char.IsLetterOrDigit(prev));
            if (boundary && current.Length > 0)
            {
                words.Add(Fold(current.ToString()));
                current.Clear();
            }
            if (char.IsLetterOrDigit(c))
                current.Append(c);
            prev = c;
        }
        if (current.Length > 0)
            words.Add(Fold(current.ToString()));
        // "x files" style ids ("dLYAyUk") stay as noise words: they match nothing
        return words;
    }

    private static string Fold(string text)
    {
        var lower = text.ToLower(CultureInfo.GetCultureInfo("tr-TR"));
        var sb = new StringBuilder(lower.Length);
        foreach (var c in lower)
        {
            sb.Append(c switch
            {
                'ı' => 'i',
                'ş' => 's',
                'ğ' => 'g',
                'ü' => 'u',
                'ö' => 'o',
                'ç' => 'c',
                'â' => 'a',
                'î' => 'i',
                'û' => 'u',
                _ => c,
            });
        }
        return sb.ToString();
    }
}
