# Local Models Specification

## Purpose

Catálogo de modelos locales, descarga/importación, selección y estado de Ollama.

## Requirements

### Requirement: Catálogo y estado

El sistema MUST listar los modelos del catálogo con su estado (instalado, no instalado, descargando) y MUST indicar el modelo seleccionado.

#### Scenario: Listado
- GIVEN parakeet-v3 instalado y whisper-base no
- WHEN se abre Modelos
- THEN parakeet-v3 aparece instalado y whisper-base descargable

### Requirement: Descarga e importación

Las descargas MUST verificar sha256 del catálogo y mostrar progreso; un fallo MUST dejar el modelo como no instalado. Se MUST poder importar un modelo desde disco.

#### Scenario: Hash inválido
- GIVEN una descarga cuyo sha256 no coincide
- WHEN termina
- THEN se descarta el archivo, se muestra error y el modelo sigue no instalado

#### Scenario: Importar
- GIVEN una carpeta de modelo válida
- WHEN el usuario la importa
- THEN el modelo aparece instalado

### Requirement: Selección

`select_model(id)` MUST aceptar solo modelos instalados del catálogo local y persistirlo.

#### Scenario: Modelo no instalado
- GIVEN whisper-base no instalado
- WHEN se llama `select_model("whisper-base")`
- THEN falla y el ajuste no cambia

### Requirement: Estado de Ollama

`check_ollama` MUST informar: servicio disponible, solo local (loopback) y modelo presente. La UI MUST mostrar cada caso.

#### Scenario: Sin servicio
- GIVEN Ollama apagado
- WHEN se consulta el estado
- THEN devuelve servicio=false y la UI muestra cómo iniciarlo

#### Scenario: Modelo ausente
- GIVEN Ollama activo sin el modelo de pulido
- WHEN se consulta
- THEN devuelve servicio=true, modelo=false
