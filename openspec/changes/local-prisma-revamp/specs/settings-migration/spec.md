# Settings Migration Specification

## Purpose

Esquema de ajustes v2: forzar offline, garantizar un modelo local válido y no repetir el onboarding a usuarios existentes.

## Requirements

### Requirement: Esquema versionado

`AppSettings` MUST incluir `settingsSchema`. Al leer un esquema < 2 el sistema MUST migrar y persistir el resultado en la primera lectura. Los campos desconocidos MUST ignorarse.

#### Scenario: Persistencia
- GIVEN ajustes con schema 1
- WHEN se leen por primera vez
- THEN se guardan con schema 2 y la segunda lectura no modifica nada

### Requirement: Usuario legacy en la nube

El sistema MUST ignorar los campos heredados de proveedores, formateo alojado y modo comando. Si `model` no está en el catálogo local, MUST elegir `parakeet-v3` si está instalado, otro modelo batch instalado o `whisper-base` si no hay ninguno. Si `realtime.model` es inválido, MUST usar `nemotron-streaming`. MUST mantener `onboardingComplete`, `setupVerified`, `hotkey` e `inlineDraft`.

#### Scenario: Configurado en la nube
- GIVEN config.json con provider "openai", model "gpt-4o-transcribe", realtime.provider "mistral", onboardingComplete=true
- WHEN se cargan los ajustes
- THEN `model` y `realtime.model` son selecciones locales válidas y los campos de proveedor se ignoran
- AND onboardingComplete sigue true y no se muestra el onboarding

#### Scenario: Modelo local no instalado
- GIVEN el usuario legacy sin ningún modelo instalado
- WHEN arranca la app
- THEN aparece un aviso descartable en Modelos y NO el onboarding

#### Scenario: Idioma francés
- GIVEN `uiLanguage`="fr"
- WHEN se migra
- THEN `uiLanguage`="auto"

#### Scenario: Pulido unificado
- GIVEN liveCleanup.enabled=true y pasteAtEnd=false
- WHEN se migra
- THEN el interruptor único de pulido refleja ambos de forma coherente y `inlineDraft` no cambia

### Requirement: Sin reseteo silencioso

Un JSON legacy válido MUST NOT caer en `unwrap_or_default`. Un JSON corrupto MAY volver a valores por defecto.

#### Scenario: Fixture legacy
- GIVEN un fixture real de usuario configurado en la nube
- WHEN se parsea
- THEN `onboardingComplete` es true (prueba de regresión)

### Requirement: Datos no destructivos

La migración MUST NOT borrar las tablas history/snippets ni los JSON de proveedores.

#### Scenario: Datos intactos
- GIVEN una base con history y snippets
- WHEN se migra
- THEN las tablas conservan sus filas
