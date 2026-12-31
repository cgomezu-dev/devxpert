Cuando se pidan diagramas de arquitectura en Devxpert, usa la guía local [devxpert-mermaid](skills/devxpert-mermaid/SKILL.md). El ejemplo de referencia es [Arquitectura de Devxpert](docs/arquitectura.html).

## Git y publicación autorizados

Cuando el usuario solicite subir Devxpert a GitHub, el agente queda autorizado a inicializar y actualizar el repositorio local, configurar el remoto indicado por el usuario, preparar commits firmados con la clave SSH local y ejecutar push al repositorio de la cuenta del usuario. Verifica el destino y el contenido antes de publicar. Excluye datos locales, logs, claves y artefactos generados. No publiques en repositorios de terceros ni cambies visibilidad o permisos sin instrucción explícita.

La firma de commits se configura localmente con gpg.format=ssh, user.signingkey apuntando a la clave pública SSH de firma y commit.gpgsign=true. Nunca leas ni imprimas claves privadas. Si el sistema operativo o sandbox impide escrituras en .git, explica el bloqueo concreto. Las instrucciones de este archivo no modifican permisos del sandbox ni del sistema operativo.

Mantén el código Rust con prácticas idiomáticas. Antes de entregar cambios ejecuta cargo fmt, cargo check, cargo test y cargo clippy --all-targets -- -D warnings cuando estén disponibles.
