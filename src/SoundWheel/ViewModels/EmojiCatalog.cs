namespace SoundWheel.ViewModels;

/// <summary>A titled group of the emoji picker.</summary>
public sealed record EmojiGroup(string Name, IReadOnlyList<string> Emojis);

/// <summary>Emojis offered by the picker; only ones the Windows emoji font draws in colour.</summary>
public static class EmojiCatalog
{
    public static IReadOnlyList<EmojiGroup> Groups { get; } = new[]
    {
        Group("Sık kullanılan", "📯 🥁 😂 🤣 😐 👏 🔥 💀 🎉 😱 😎 🤔 😡 😭 👀 💥 🚨 ⚡ 🎵 🔊 📢 🎤 🎮 🏆 🤬 🥳 😳 🫡 🗿 🤌"),
        Group("Yüzler", "😀 😃 😄 😁 😆 😅 🥲 😊 😇 🙂 🙃 😉 😌 😍 🥰 😘 😗 😙 😚 😋 😛 😝 😜 🤪 🤨 🧐 🤓 🥸 🤩 😏 😒 😞 😔 😟 😕 🙁 ☹️ 😣 😖 😫 😩 🥺 😢 😤 😠 🤯 😶 🫠 🫢 🤫 🤭 🥱 😴 🤤 😪 😵 🤐 🥴 🤢 🤮 🤧 😷 🤒 🤕 🤑 🤠 😬 🙄 😮 😯 😲 🥶 🥵 😓 😥 😨 😰 😈 👿 🤡 👹 👺 💩 👻 ☠️ 👽 👾 🤖 🎃 😺 😹 😻 🙀 😿 😾"),
        Group("El ve insanlar", "👍 👎 👌 🤏 ✌️ 🤞 🫰 🤟 🤘 🤙 👈 👉 👆 👇 ☝️ ✋ 🤚 🖐️ 🖖 👋 🫶 👐 🙌 🤲 🤝 🙏 ✍️ 💅 🤳 💪 🦾 🖕 👊 ✊ 🤛 🤜 🧠 👁️ 👅 👄 🫦 👶 🧒 👦 👧 🧑 👨 👩 🧓 👴 👵 🙋 🙅 🙆 🤷 🤦 🙇 🕺 💃 🧙 🧚 🧛 🧜 🧝 🧞 🧟 🦸 🦹 🥷 👮 💂 🕵️ 👷 🤴 👸 🎅 🤶 👼 🏃 🚶 🧘 🏋️ 🤺 🏄 🏊"),
        Group("Hayvanlar ve doğa", "🐸 🐶 🐱 🐭 🐹 🐰 🦊 🐻 🐼 🐨 🐯 🦁 🐮 🐷 🐽 🐵 🙈 🙉 🙊 🐔 🐧 🐦 🐤 🦆 🦅 🦉 🦇 🐺 🐗 🐴 🦄 🐝 🐛 🦋 🐌 🐞 🐜 🦗 🕷️ 🦂 🐢 🐍 🦎 🦖 🦕 🐙 🦑 🦐 🦀 🐡 🐠 🐟 🐬 🐳 🐋 🦈 🐊 🐅 🐆 🦓 🦍 🐘 🦛 🦏 🐪 🦒 🦘 🐐 🐑 🐓 🦃 🦚 🦜 🦢 🐁 🐀 🐿️ 🦔 🌵 🌲 🌴 🍀 🍁 🍄 🌹 🌻 🌸 🌍 🌙 ☀️ ⭐ 🌈 ☁️ ⛈️ ❄️ ☃️ 🌊 🌋"),
        Group("Yiyecek", "🍎 🍌 🍉 🍇 🍓 🍒 🍑 🥭 🍍 🥥 🥝 🍅 🍆 🥑 🥦 🌽 🌶️ 🥕 🧄 🧅 🥔 🍞 🥐 🧀 🥚 🍳 🥓 🍗 🍖 🌭 🍔 🍟 🍕 🥪 🌮 🌯 🥗 🍝 🍜 🍣 🍤 🍙 🍚 🍦 🍩 🍪 🎂 🍰 🧁 🍫 🍬 🍭 🍿 🥤 🧃 ☕ 🍵 🍺 🍻 🥂 🍷 🥃 🍸 🍹 🧊"),
        Group("Aktivite ve oyun", "⚽ 🏀 🏈 ⚾ 🎾 🏐 🏉 🎱 🏓 🏸 🏒 🥊 🥋 ⛳ 🏹 🎣 🛹 ⛸️ 🎿 🏆 🥇 🥈 🥉 🏅 🎖️ 🎮 🕹️ 🎲 ♟️ 🧩 🎯 🎳 🎰 🃏 🀄 🎭 🎨 🎪 🎟️ 🎫"),
        Group("Müzik ve ses", "🎵 🎶 🎼 🎤 🎧 📻 🎷 🎸 🎹 🎺 🎻 🪕 🥁 🪘 🔔 🔕 📢 📣 📯 🔈 🔉 🔊 🔇 🎙️ 🎚️ 🎛️ 📀 💿"),
        Group("Eşya", "🔫 💣 🧨 🗡️ ⚔️ 🛡️ 🪓 🔪 🏹 🔨 🛠️ ⛏️ 🔧 🔩 ⚙️ 🧲 💰 💵 💸 💳 💎 ⏰ ⌛ ⏳ 📱 💻 🖥️ ⌨️ 🖱️ 📷 📸 🎥 📹 📞 ☎️ 📺 🔦 💡 🕯️ 🧯 🛒 🎁 🎈 🎀 🎊 🎉 🪄 🔮 🧿 💊 💉 🩸 🧻 🚽 🛁 🔑 🗝️ 🚪 🪑 🛏️ 📦 📫 ✉️ 📝 📚 📌 📎 ✂️ 🔒 🔓"),
        Group("Ulaşım ve yerler", "🚗 🚕 🚙 🚌 🏎️ 🚓 🚑 🚒 🚚 🚜 🏍️ 🛵 🚲 🛴 🚨 🚦 🚂 🚆 🚇 ✈️ 🛫 🛬 🚁 🚀 🛸 🛰️ ⛵ 🚤 🛳️ ⚓ 🏠 🏡 🏢 🏥 🏦 🏫 🏰 🏯 🗼 🗽 🕌 ⛪ 🏟️ 🎡 🎢 🗻 🏝️ 🏜️ 🌃 🌆 🌉"),
        Group("Semboller", "❤️ 🧡 💛 💚 💙 💜 🖤 🤍 🤎 💔 ❣️ 💕 💞 💓 💗 💖 💘 💝 💯 💢 💫 💦 💨 🕳️ 💬 💭 💤 ✨ ❓ ❔ ❗ ❕ ‼️ ⁉️ ✅ ☑️ ✔️ ❌ ❎ ➕ ➖ ➗ ✖️ 🔴 🟠 🟡 🟢 🔵 🟣 ⚫ ⚪ 🟥 🟩 🟦 ⚠️ 🚫 ⛔ 📛 🔞 ☢️ ☣️ 🆗 🆒 🆕 🆓 🆘 🔝 🔙 🔜 ♻️ 🏁 🚩 🏳️ 🏴 ▶️ ⏸️ ⏹️ ⏺️ ⏭️ ⏮️ 🔁 🔀 ☮️ ☯️ ♾️ 💲"),
    };

    private static readonly (int GroupIndex, string[] Tags)[] GroupTags =
    {
        (0, new[] { "sik", "populer", "frequent", "popular" }),
        (1, new[] { "yuz", "surat", "ifade", "face", "smile", "emoji" }),
        (2, new[] { "el", "insan", "hand", "people", "person" }),
        (3, new[] { "hayvan", "doga", "animal", "nature" }),
        (4, new[] { "yiyecek", "yemek", "icecek", "food", "drink" }),
        (5, new[] { "aktivite", "oyun", "spor", "activity", "game", "sport" }),
        (6, new[] { "muzik", "ses", "music", "sound", "audio" }),
        (7, new[] { "esya", "alet", "object", "tool", "item" }),
        (8, new[] { "ulasim", "arac", "yer", "transport", "travel", "place" }),
        (9, new[] { "sembol", "isaret", "kalp", "renk", "symbol", "sign", "color" }),
    };

    /// <summary>Filters emoji groups by Turkish/English keywords, category names, or pasted emoji.</summary>
    public static IReadOnlyList<EmojiGroup> Search(string? query)
    {
        var raw = (query ?? string.Empty).Trim();
        if (raw.Length == 0)
            return Groups;

        var results = new List<EmojiGroup>();
        var direct = new List<string>();
        var seen = new HashSet<string>();

        // If user pasted an actual emoji (contains non-ASCII symbol/surrogate), offer it first.
        if (raw.Any(c => char.IsSurrogate(c) || c > 0x2000))
        {
            if (seen.Add(raw))
                direct.Add(raw);
        }

        foreach (var e in Services.EmojiGuesser.SearchEmojis(raw))
        {
            if (seen.Add(e))
                direct.Add(e);
        }

        if (direct.Count > 0)
            results.Add(new EmojiGroup(Services.LocalizationManager.T("Sonuçlar", "Results"), direct));

        var folded = FoldSimple(raw);
        if (folded.Length >= 2)
        {
            foreach (var (idx, tags) in GroupTags)
            {
                var g = Groups[idx];
                if (FoldSimple(g.Name).Contains(folded, StringComparison.Ordinal)
                    || tags.Any(t => t.Contains(folded, StringComparison.Ordinal)))
                {
                    results.Add(g);
                }
            }
        }

        return results;
    }

    private static string FoldSimple(string s) => s.ToLowerInvariant()
        .Replace('ı', 'i').Replace('ş', 's').Replace('ğ', 'g')
        .Replace('ü', 'u').Replace('ö', 'o').Replace('ç', 'c');

    private static EmojiGroup Group(string name, string emojis) =>
        new(name, emojis.Split(' ', StringSplitOptions.RemoveEmptyEntries));
}
