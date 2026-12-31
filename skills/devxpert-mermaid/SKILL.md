---
name: devxpert-mermaid
description: Crear o actualizar documentación de arquitectura en HTML con Mermaid para Devxpert cuando se pidan diagramas de componentes, secuencia o decisión.
---

Lee primero los módulos y las pruebas del flujo solicitado. Usa docs/arquitectura.html desde la raíz como plantilla visual. Conserva la navegación por anclas, el fondo claro, los títulos en español, la fuente Mermaid desplegable y la vista sin conexión.

Por defecto entrega un HTML con tres vistas del mismo caso, salvo que el usuario acote el alcance.

1. Componentes con flowchart LR. Agrupa responsabilidades y etiqueta dependencias. Distingue las extensiones futuras.
2. Secuencia con sequenceDiagram. Identifica participantes, llamadas, respuestas y repeticiones. Usa una solicitud concreta.
3. Decisión con flowchart TD. Formula preguntas en rombos, etiqueta las ramas y muestra cómo resolver bloqueos.

Mantén los nombres de agentes y estados del producto. Describe explícitamente qué se simula. No incluyas datos privados. Actualiza la vista local junto con la fuente. Comprueba los enlaces, los caminos de decisión y el render con Mermaid cuando esté disponible. Indica si solo pudiste verificar la estructura.
