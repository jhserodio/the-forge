#!/usr/bin/env python3
"""Point out added text that may not be in English. It reports and never blocks.

Usage: language.py BASE [HEAD]    lines added since BASE, and the commit messages;
                                  without HEAD, the working tree and new files too
       language.py --all          every tracked file

It looks for common Portuguese and Spanish words, on this machine. One word is enough
when it cannot be anything else; the others need company. A line that has to keep
such text ends with the marker `language-data:` and the reason.
"""
import json, os, re, subprocess, sys, unicodedata

MARK = "language-data:"
SKIP = re.compile(r"(^|/)(Cargo\.lock|LICENSE|ci/language\.py)$|\.svg$")
CERTAIN = set("""
não nao você vocês voce também tambem então entao usuário usuários padrão nenhum nenhuma arquivo arquivos inválido inválida
inválidos obrigatório obrigatória está estão até já só ficheiro ficheiros diretório diretórios saída número início
possível impossível necessário variável variáveis expressão conteúdo memória código página falhou desconhecido desconhecida
também también después usuario usuarios contraseña archivo archivos fichero ficheros directorio directorios ningún ninguna
falló línea líneas órdenes orden tamaño más aquí así sólo según través válido válida válidos código página índice
nombre nombres desconocido desconocida puede pueden debe deben tiene demasiado demasiados
configuração configurações instalação versão função opção descrição configuración instalación versión función opción
""".split())
PAIRS = set("""
aos dos das pelo pela pelos pelas mais foi seu sua seus suas esta esse essa isso isto quando porque ainda agora apenas
depois sobre como onde muito mesmo cada entre outro outra outros falha erro erros modelo modelos caminho comando comandos
tamanho senha chave texto linha linhas ativo vazio novo nova instalar executar baixar iniciar parar abrir fechar mostrar
adicionar adiciona corrigir corrige remover criar usar rodar encontrado encontrada existe pode podem deve devem precisa
faltando nome nomes valor valores entrada argumento argumentos opções tipo lista programa processo sistema dados grupo
antes una pero cuando porque falta fallo carpeta ejecutar cerrar crear leer escribir salida opciones cadena esperaba sido
otro otra otros todos todas esperado inesperado permite permitido campo tarea servicio paquete paquetes clave claves
""".split())
# Also English, code or names: they never decide by themselves, unless there are many.
WEAK = set("""
ao para por los las el la en es un del al con de da na em um com ou se sin sem que uma uno este pasta
antes sobre das dos lista campo ser hay
""".split())
# Endings that English does not have. Capitalized words may be names, such as Conceição.
ENDING = re.compile(r"\b[a-zà-ÿ]*(?:ção|ções|são|sões|ción|sión)\b")


def suspicious(text):
    """The words that make `text` look like another language, or nothing."""
    if MARK in text:
        return []
    text = unicodedata.normalize("NFC", text)
    text = re.sub(r"\w+://\S+|[\w.-]+\.(com|org|br|es|pt)\b\S*", " ", text)
    text = re.sub(r"([a-z])([A-Z])", r"\1 \2", text)
    words = {w.lower() for w in re.findall(r"[^\W\d_]+", text)}
    certain, others, weak = words & CERTAIN | set(ENDING.findall(text)), words & PAIRS - WEAK, words & WEAK
    enough = certain or len(others) > 1 or (others and weak) or len(weak) > 3
    return sorted(certain | others | weak) if enough else []


def git(*args):
    out = subprocess.run(["git", "-c", "core.quotePath=false", *args], capture_output=True)
    if out.returncode:
        sys.exit(f"git {args[0]}: {out.stderr.decode(errors='replace').strip()}")
    return out.stdout.decode(errors="replace")


def whole(path):
    if os.path.islink(path) or not os.path.isfile(path):
        return
    with open(path, "rb") as file:
        content = file.read()
    if b"\0" not in content:
        for number, line in enumerate(content.decode(errors="replace").split("\n"), 1):
            yield path, number, line


def added(base, head):
    """Each added line: file, number and text."""
    start = git("merge-base", base, head or "HEAD").strip()
    diff = git("diff", "--no-color", "--no-ext-diff", "--unified=0", "--no-prefix", start, *([head] if head else []))
    path, number, left = None, 0, 0
    for line in diff.split("\n"):
        if left and line.startswith("+"):
            yield path, number, line[1:]
            number, left = number + 1, left - 1
        elif found := re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", line):
            number, left = int(found[1]), int(found[2] or 1)
        elif line.startswith("+++ "):
            path = line[4:].rstrip("\t")
    for commit in git("rev-list", "--no-merges", f"{start}..{head or 'HEAD'}").split():
        for line in git("show", "-s", "--format=%B", commit).split("\n"):
            yield f"commit {commit[:9]}", None, line
    if not head:
        for path in git("ls-files", "--others", "--exclude-standard", "-z").split("\0"):
            yield from whole(path)


def pull_request():
    path = os.environ.get("GITHUB_EVENT_PATH")
    if path and os.path.isfile(path):
        with open(path) as file:
            about = json.load(file).get("pull_request") or {}
        for part in ("title", "body"):
            for line in (about.get(part) or "").splitlines():
                yield f"pull request {part}", None, line


def main(args):
    if not args or len(args) > 2:
        sys.exit(__doc__)
    if args == ["--all"]:
        lines = (line for path in git("ls-files", "-z").split("\0") for line in whole(path))
    else:
        lines = [*added(args[0], args[1] if len(args) > 1 else None), *pull_request()]
    count = 0
    for path, number, text in lines:
        words = None if SKIP.search(path) else suspicious(text)
        if not words:
            continue
        count += 1
        place = f"{path}:{number}" if number else path
        if place.startswith("::"):  # a file name is not an order to GitHub
            place = f"./{place}"
        shown = f"may not be in English ({', '.join(words)}): {text.strip()[:160]}"
        print(f"{place}: {shown}")
        if os.environ.get("GITHUB_ACTIONS") and number:
            safe = lambda s: s.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
            name = safe(path).replace(":", "%3A").replace(",", "%2C")
            print(f"::warning file={name},line={number}::{safe(shown)}")
    print(f"{count} lines to look at. This is a hint, not a verdict." if count else "No other language found.")


main(sys.argv[1:])
