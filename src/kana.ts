// Transcription romaji → katakana des noms de plugins (Hansoku → ハンソク).
// Renvoie null si le nom n'est pas du romaji transcriptible.

const VOWELS = "aiueo";

const TABLE: Record<string, string> = {
  a: "ア", i: "イ", u: "ウ", e: "エ", o: "オ",
  ka: "カ", ki: "キ", ku: "ク", ke: "ケ", ko: "コ",
  ga: "ガ", gi: "ギ", gu: "グ", ge: "ゲ", go: "ゴ",
  sa: "サ", shi: "シ", si: "シ", su: "ス", se: "セ", so: "ソ",
  za: "ザ", ji: "ジ", zi: "ジ", zu: "ズ", ze: "ゼ", zo: "ゾ",
  ta: "タ", chi: "チ", ti: "チ", tsu: "ツ", tu: "ツ", te: "テ", to: "ト",
  da: "ダ", di: "ヂ", du: "ヅ", de: "デ", do: "ド",
  na: "ナ", ni: "ニ", nu: "ヌ", ne: "ネ", no: "ノ",
  ha: "ハ", hi: "ヒ", fu: "フ", hu: "フ", he: "ヘ", ho: "ホ",
  ba: "バ", bi: "ビ", bu: "ブ", be: "ベ", bo: "ボ",
  pa: "パ", pi: "ピ", pu: "プ", pe: "ペ", po: "ポ",
  ma: "マ", mi: "ミ", mu: "ム", me: "メ", mo: "モ",
  ya: "ヤ", yu: "ユ", yo: "ヨ",
  ra: "ラ", ri: "リ", ru: "ル", re: "レ", ro: "ロ",
  wa: "ワ", wo: "ヲ",
  kya: "キャ", kyu: "キュ", kyo: "キョ", gya: "ギャ", gyu: "ギュ", gyo: "ギョ",
  sha: "シャ", shu: "シュ", sho: "ショ", ja: "ジャ", ju: "ジュ", jo: "ジョ",
  cha: "チャ", chu: "チュ", cho: "チョ", nya: "ニャ", nyu: "ニュ", nyo: "ニョ",
  hya: "ヒャ", hyu: "ヒュ", hyo: "ヒョ", bya: "ビャ", byu: "ビュ", byo: "ビョ",
  pya: "ピャ", pyu: "ピュ", pyo: "ピョ", mya: "ミャ", myu: "ミュ", myo: "ミョ",
  rya: "リャ", ryu: "リュ", ryo: "リョ",
};

export function toKatakana(name: string): string | null {
  const s = name.toLowerCase();
  if (!/^[a-z\s-]+$/.test(s)) return null;
  let out = "";
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === " " || c === "-") {
      out += "・";
      i++;
      continue;
    }
    // Consonne doublée (Hokkaido, Kitte) : petit tsu.
    if (c !== "n" && !VOWELS.includes(c) && s[i + 1] === c) {
      out += "ッ";
      i++;
      continue;
    }
    const syllable = [3, 2, 1].map((n) => s.slice(i, i + n)).find((k) => k in TABLE);
    if (syllable) {
      out += TABLE[syllable];
      i += syllable.length;
      continue;
    }
    // « n » final ou devant une consonne : ン.
    if (c === "n") {
      out += "ン";
      i++;
      continue;
    }
    return null;
  }
  return out || null;
}
