// Rendu Markdown minimal et sûr pour les notes de version GitHub.
// Tout le texte est échappé AVANT la mise en forme : aucun HTML brut ne passe.

export const esc = (s: string): string =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);

function inline(raw: string): string {
  // Les segments `code` sont protégés des autres transformations.
  return raw
    .split(/(`[^`]+`)/g)
    .map((part) => {
      if (/^`[^`]+`$/.test(part)) return `<code>${esc(part.slice(1, -1))}</code>`;
      return esc(part)
        .replace(/\[([^\]]+)\]\((https:\/\/[^\s)]+)\)/g, '<a href="#" data-href="$2">$1</a>')
        .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
        .replace(/__([^_]+)__/g, "<strong>$1</strong>")
        .replace(/(^|[^*\w])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>");
    })
    .join("");
}

const LIST = /^\s*([-*+]|\d+[.)])\s+/;

export function renderMarkdown(src: string): string {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  let html = "";
  let para: string[] = [];
  const flush = () => {
    if (para.length) html += `<p>${inline(para.join(" "))}</p>`;
    para = [];
  };

  for (let i = 0; i < lines.length; ) {
    const line = lines[i];
    if (/^\s*```/.test(line)) {
      flush();
      const buf: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i])) buf.push(lines[i++]);
      i++;
      html += `<pre><code>${esc(buf.join("\n"))}</code></pre>`;
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      flush();
      const level = Math.min(heading[1].length + 2, 6); // # → h3 dans le tiroir
      html += `<h${level}>${inline(heading[2])}</h${level}>`;
      i++;
      continue;
    }
    if (LIST.test(line)) {
      flush();
      const ordered = /^\s*\d/.test(line);
      let items = "";
      while (i < lines.length && LIST.test(lines[i]) && /^\s*\d/.test(lines[i]) === ordered) {
        items += `<li>${inline(lines[i].replace(LIST, ""))}</li>`;
        i++;
      }
      html += ordered ? `<ol>${items}</ol>` : `<ul>${items}</ul>`;
      continue;
    }
    if (/^\s*(-{3,}|\*{3,})\s*$/.test(line)) {
      flush();
      html += "<hr>";
      i++;
      continue;
    }
    if (/^>\s?/.test(line)) {
      flush();
      html += `<blockquote>${inline(line.replace(/^>\s?/, ""))}</blockquote>`;
      i++;
      continue;
    }
    if (/^\s*$/.test(line)) flush();
    else para.push(line.trim());
    i++;
  }
  flush();
  return html || '<p class="muted">Aucune note de version pour cette release.</p>';
}
