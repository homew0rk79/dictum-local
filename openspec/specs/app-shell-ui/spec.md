# App Shell UI Specification

## Purpose

Shell Prisma: estructura por features, i18n ES/EN, tokens de diseño y pantallas Inicio, cápsula, Vocabulario, Modelos, Ajustes y Onboarding.

## Requirements

### Requirement: i18n ES/EN

Los textos MUST salir de un catálogo con claves ES/EN (sin FR). `auto` MUST resolver por `navigator.language` a es/en, con ES por defecto.

#### Scenario: Idioma del navegador
- GIVEN uiLanguage="auto" y navegador "en-US"
- WHEN carga la UI
- THEN se muestra en inglés

#### Scenario: Claves completas
- GIVEN el catálogo
- WHEN corre el test
- THEN toda clave tiene ES y EN

### Requirement: Navegación y tema

El shell MUST ofrecer navegación a Inicio, Vocabulario, Modelos y Ajustes, y tema claro/oscuro con tokens CSS. MUST NOT existir pantallas de Historial ni Snippets.

#### Scenario: Navegación
- GIVEN la app cargada
- WHEN el usuario elige Vocabulario
- THEN se muestra esa pantalla y el ítem queda activo

### Requirement: Inicio

Inicio MUST mostrar el estado de dictado, el motor activo, la última dictación (crudo vs final, correcciones aplicadas, indicador de pulido) y la acción "añadir término".

#### Scenario: Con correcciones
- GIVEN `last_dictation` con 1 corrección
- WHEN se abre Inicio
- THEN se ven crudo y final y la corrección "cloud code → Claude Code"

#### Scenario: Vacío
- GIVEN sin dictación
- WHEN se abre Inicio
- THEN se muestra un estado vacío sin botón de añadir

### Requirement: Cápsula flotante

La cápsula MUST mostrar estado (grabando/procesando) y los parciales en Live; los parciales corregidos son solo de visualización.

#### Scenario: Grabando
- GIVEN dictado en curso
- WHEN hay parciales
- THEN la cápsula muestra el estado grabando y el texto parcial
- AND si el texto no cabe, se ven las últimas palabras y se recortan las primeras

### Requirement: Vocabulario (pantalla)

La pantalla MUST listar entradas, permitir crear/editar/eliminar/habilitar, mostrar errores de validación de Rust y ofrecer la caja "probar" vía `test_vocabulary`.

#### Scenario: Probar
- GIVEN entrada "Claude Code"/"cloud code"
- WHEN el usuario escribe "cloud code" en probar
- THEN ve "Claude Code" y la corrección aplicada

#### Scenario: Error de colisión
- GIVEN una variante duplicada
- WHEN guarda
- THEN el diálogo muestra el error y permanece abierto

#### Scenario: Editar y probar una entrada contextual
- GIVEN el usuario activa «Decidir por contexto» al editar un término
- THEN el diálogo destaca el campo «Significado» con un ejemplo y explica que requiere pulido y qué sucede si falla
- AND la lista marca el término como contextual
- WHEN «Probar» detecta una variante contextual habilitada tras aplicar los reemplazos fijos
- THEN muestra que la corrección depende del contexto

### Requirement: Ajustes

Ajustes MUST cubrir micrófono, hotkey y modo, inserción, pulido, idioma y tema, sin opciones de nube.

#### Scenario: Sin nube
- GIVEN Ajustes
- WHEN se revisan sus secciones
- THEN no hay proveedor, claves ni sync

### Requirement: Onboarding

El onboarding MUST mostrarse solo si `onboardingComplete` es false, guiar hasta tener un modelo local instalado y seleccionado, y al terminar MUST fijar `onboardingComplete`=true.

#### Scenario: Primera ejecución
- GIVEN ajustes por defecto
- WHEN arranca la app
- THEN se muestra el onboarding y no el shell

#### Scenario: Completado
- GIVEN onboardingComplete=true
- WHEN arranca
- THEN se muestra Inicio directamente

#### Scenario: Finalizar
- GIVEN el usuario instaló y eligió un modelo
- WHEN termina el asistente
- THEN `onboardingComplete`=true y no reaparece al reiniciar
