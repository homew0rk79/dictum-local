"""Verifica que validate_new (port de format.rs) cumple los tests de Rust. Sin red."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from polish_bench import (validate_new as v, messages_new, CLEANUP_SHOTS, TAMBIEN_SHOTS, raw_units,
                          polish_new, finalize_without_model)


def V(raw, out, d=()):
    return v(raw, out, list(d))[0]


ok = []  # (nombre, resultado)


def check(name, cond):
    ok.append((name, bool(cond)))


# --- tests existentes de format.rs
raw = "eh cambie a Windows y I definately reviewed el pull request con git --stat"
c = "Cambié a Windows y I definitely reviewed el pull request con git --stat."
check("bilingual", V(raw, c, ["pull request"]) == c)
raw = "Quiero que revises el pull request antes de hacer merch al main"
c = "Quiero que revises el pull request antes de hacer merge al main."
check("misheard", V(raw, c, ["pull request", "main"]) == c)
check("misheard-en", V(raw, "I want you to review the pull request before merging to main.", ["pull request", "main"]) is None)
c = "Quiero que revises el pull request antes de hacer merge a main."
for r in ["Quiero que reviser pull request antes de hacer Merchand Main", "Quiero que reviser pull request antes de hacer Merch and Main"]:
    check("joined " + r[-12:], V(r, c) == c)
check("merchand-sin-contexto", V("Quiero hacer Merchand Main", "Quiero hacer merge a main.") is None)
for r, o, e in [
    ("Quiero que revises el pull request para poder hacer merge a main", "Quiero que revises el pull request para poder hacer merge a main", "Quiero que revises el pull request para poder hacer merge a main."),
    # CAMBIO vs Rust previo: sin '?' en el raw, un ¿ agregado por el modelo se elimina.
    ("Ya revisaste el pull request", "¿Ya revisaste el pull request", "Ya revisaste el pull request."),
    ("Ejecuta git --stat", "Ejecuta git --stat", "Ejecuta git --stat"),
]:
    check("ending " + r[:12], V(r, o) == e)
raw = "Quiero que revise circull request para poder hacer el Merchant Main."
c = "Quiero que revise el pull request para poder hacer el merge main."
check("git-terms", V(raw, c) == c)
check("git-terms-neg", V(raw, "Quiero que revise el pull request para poder hacer el merge.") is None)
raw = "A ver probando que también suena, que también se ve"
c = "A ver, probando qué tan bien suena, qué tan bien se ve."
check("tan-bien", V(raw, c) == c)
for a, ch in [("El micrófono también suena.", "El micrófono tan bien suena."), ("Para que también se oiga.", "Para qué tan bien se oiga.")]:
    check("aditivo-rechaza " + a[:10], V(a, ch) is None)
    check("aditivo-igual " + a[:10], V(a, a) == a)
raw = "A ver, probando que también suena  Quiero ver que también ejecuta También considero que es una buena idea."
c = "A ver, probando qué tan bien suena. Quiero ver qué tan bien ejecuta. También considero que es una buena idea."
check("mixed-tambien", V(raw, c) == c)
raw = "Mariana no aprueba el pull request D-123 y tampoco ejecuta git --stat"
for i, ch in enumerate([raw.replace("no aprueba", "aprueba"), raw.replace("D-123", "D-321"), raw.replace("Mariana", "Mariama"),
                        raw.replace("tampoco", "tampico"), raw.replace("pull request", "pull requist"), raw.replace("git --stat", "git stat")]):
    check(f"protecciones-{i}", V(raw, ch, ["pull request"]) is None)

# --- tests nuevos
raw = "¿Lo revisas hoy?"
check("prosodia-igual", V(raw, raw) == raw)
for o in ["Lo revisas hoy", "Lo revisas hoy.", "lo revisas hoy?"]:
    check("prosodia-restaura " + o, V(raw, o) == raw)
raw = "Terminé el refactor. ¿Lo revisas hoy?"
check("mixto-igual", V(raw, raw) == raw)
check("mixto-restaura", V(raw, "Terminé el refactor. Lo revisas hoy.") == raw)
check("prosodia-sin-¿", V("terminé el refactor lo revisas hoy?", "Terminé el refactor. Lo revisas hoy") == "Terminé el refactor. ¿Lo revisas hoy?")
for o in ["¿Ya terminaste el refactor?", "¿Ya terminaste el refactor", "Ya terminaste el refactor?"]:
    check("quita-¿ " + o, V("Ya terminaste el refactor", o) == "Ya terminaste el refactor.")
for r, o, e in [
    ("Cómo configuro el webhook", "Cómo configuro el webhook", "¿Cómo configuro el webhook?"),
    ("cómo configuro el webhook", "cómo configuro el webhook.", "¿Cómo configuro el webhook?"),
    ("Qué hora es.", "Qué hora es.", "¿Qué hora es?"),
    ("por que falla el test", "Por qué falla el test", "¿Por qué falla el test?"),
    ("a que hora empieza", "A qué hora empieza.", "¿A qué hora empieza?"),
    ("Qué tan bien funciona el modelo", "¿Qué tan bien funciona el modelo?", "¿Qué tan bien funciona el modelo?"),
    ("que bien funciona el modelo", "Qué bien funciona el modelo", "Qué bien funciona el modelo."),
    ("no sé que hora es", "No sé qué hora es.", "No sé qué hora es."),
    ("dime como configuro el webhook", "Dime cómo configuro el webhook", "Dime cómo configuro el webhook."),
    ("quiero saber si pasó", "Quiero saber si pasó.", "Quiero saber si pasó."),
]:
    check("directa/indirecta " + r, V(r, o) == e)
check("mayúsculas", V("hola. ya terminé", "hola. ya terminé") == "Hola. Ya terminé.")
check("mayúsculas-git", V("git --stat muestra los cambios", "git --stat muestra los cambios") == "git --stat muestra los cambios.")
check("mayúsculas-dict", V("pull request listo para revisar", "pull request listo para revisar", ["pull request"]) == "pull request listo para revisar.")
check("tan-bien-como", V("no suena también como antes", "No suena tan bien como antes.") == "No suena tan bien como antes.")
check("tan-bien-que", V("salió también que no hubo errores", "Salió tan bien que no hubo errores.") is None)
check("tags", V("hola mundo cruel", "<dictado>Hola mundo cruel.</dictado>") == "Hola mundo cruel.")
m = messages_new("qué hora es")
check("prompt-len", len(m) == 1 + len(CLEANUP_SHOTS) * 2 + 1 and m[-1]["content"] == "<dictado>qué hora es</dictado>")
mt = messages_new("también funciona")
check("prompt-tambien", "tan bien" in mt[0]["content"] and "a ver, probando" not in mt[0]["content"]
      and len(mt) == len(m) + len(TAMBIEN_SHOTS) * 2)

# --- por oración (espejo de los tests nuevos de format.rs)
USER_RAW = ("Ya terminaste el refactor Ya terminaste el refactor La revisas hoy  No sé qué era es Dime cómo configurar el "
            "Whook Primero actualizo las dependencias, luego corro los test y después hago el deploy No suena tan bien como antes.")
USER_MODEL = ("Ya terminaste el refactor. La revisas hoy. No sé qué era. Dime cómo configurar el webhook. Primero actualizo "
              "las dependencias, luego corro los test y después hago el deploy. No suena tan bien como antes.")


def units(raw, d=()):
    return [raw[a:b] for a, b in raw_units(raw, list(d))]


check("units-usuario", units(USER_RAW) == [
    "Ya terminaste el refactor", "Ya terminaste el refactor", "La revisas hoy", "No sé qué era es",
    "Dime cómo configurar el Whook Primero actualizo las dependencias, luego corro los test y después hago el deploy",
    "No suena tan bien como antes."])
check("units-puntuacion", units("Terminé el refactor. ¿Lo revisas hoy?") == ["Terminé el refactor.", "¿Lo revisas hoy?"])
check("units-doble-espacio", units("hola mundo cruel  adiós mundo cruel") == ["hola mundo cruel", "adiós mundo cruel"])
check("units-vacio", units("  ") == [] and units(" hola ") == ["hola"])
for r in ["cambié a Windows y revisé el pull request con git --stat", "terminé de configurar GitHub Actions para el repo",
          "revisé el informe de Mariana López hoy mismo", "abre el PR y luego revisa el CI sin errores",
          "ayer Mariana aprobó el cambio", "eh Hola mundo cruel", "hoy 5 Mil pesos faltan acá", "hola mundo Ya terminé todo"]:
    check("units-sin-corte " + r[:20], len(units(r)) == 1)
check("units-diccionario", len(units("terminé la revisión de ayer Kubernetes falló hoy", ["Kubernetes"])) == 1)

r = polish_new(USER_RAW, USER_MODEL)
check("salvage-texto", r["text"] == ("Ya terminaste el refactor. Ya terminaste el refactor. La revisas hoy. No sé qué era es. "
                                     "Dime cómo configurar el webhook. Primero actualizo las dependencias, luego corro los test y "
                                     "después hago el deploy. No suena tan bien como antes."))
check("salvage-unidades", (r["units_total"], r["units_polished"], r["reason"]) == (7, 5, "deleted_words"))
r = polish_new("terminé la revisión de ayer Mariana aprobó el cambio hoy", "Terminé la revisión de ayer Mariana aprobó el cambio hoy.")
check("veto-nombre", (r["text"], r["units_total"], r["units_polished"]) == (
    "Terminé la revisión de ayer Mariana aprobó el cambio hoy.", 1, 1))
out = "Creo que sí, Mariana revisó el informe de Windows, pero falta el deploy."
r = polish_new("eh creo que sí Mariana revisó el informe de Windows Pero falta el deploy", out)
check("veto-coma", (r["text"], r["units_total"], r["units_polished"]) == (out, 1, 1))
r = polish_new("Ya terminé la revisión del módulo  ¿Lo revisas hoy?", "Ya terminé la revisión del módulo.")
check("pregunta-restaurada", (r["text"], r["units_total"], r["units_polished"]) == (
    "Ya terminé la revisión del módulo. ¿Lo revisas hoy?", 2, 1))
raw = "I definately recieved the update  We seperate files that occured today"
out = "I definitely received the update. We separate files that occurred today."
r = polish_new(raw, out)
check("presupuesto-por-unidad", (r["text"], r["units_polished"]) == (out, 2) and v(raw, out)[0] is None)
r = polish_new("Mariana no aprueba el pull request D-123  Luego ejecuta git --stat hoy",
               "Mariana no aprueba el pull request D-321. Luego ejecuta git --stat hoy.", ["pull request"])
check("protegido-por-unidad", (r["text"], r["units_total"], r["units_polished"], r["reason"]) == (
    "Mariana no aprueba el pull request D-123 Luego ejecuta git --stat hoy.", 2, 1, "protected"))
fb = finalize_without_model(USER_RAW)
for o in ["", "<dictado></dictado>", "palabra " * 400, "Nada que ver con lo dictado en absoluto aquí ahora mismo."]:
    r = polish_new(USER_RAW, o)
    check("inutilizable " + o[:8], r["text"] == fb[0] and r["units_polished"] == 0)
check("sin-modelo-usuario", fb == ("Ya terminaste el refactor. Ya terminaste el refactor. La revisas hoy. No sé qué era es. "
                                   "Dime cómo configurar el Whook Primero actualizo las dependencias, luego corro los test y "
                                   "después hago el deploy. No suena tan bien como antes.", 6))
for raw, exp in [("", ""), ("terminé el refactor. lo revisas hoy?", "Terminé el refactor. ¿Lo revisas hoy?"),
                 ("dime algo  cómo configuro el webhook", "Dime algo. ¿Cómo configuro el webhook?"),
                 ("git --stat muestra los cambios", "git --stat muestra los cambios."),
                 ("cambié a Windows y revisé el pull request", "Cambié a Windows y revisé el pull request."),
                 ("hola mundo", "Hola mundo")]:
    check("sin-modelo " + raw[:14], finalize_without_model(raw)[0] == exp)
check("sin-modelo-vacio", finalize_without_model("   ")[1] == 0)

bad = [n for n, x in ok if not x]
print(len(ok), "checks;", "failed:", bad)
sys.exit(1 if bad else 0)
