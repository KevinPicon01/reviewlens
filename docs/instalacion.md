# Instalar ReviewLens en macOS

ReviewLens te ayuda a revisar pull requests de GitHub: agrupa los cambios por intención, marca
el riesgo y propone hallazgos con evidencia. Tú decides qué se publica. Funciona en Macs con
Apple Silicon y con Intel.

## 1. Instalar la app

1. Abre `ReviewLens-<version>-mac-universal.dmg` y arrastra **ReviewLens** a **Aplicaciones**.
2. Abre ReviewLens desde Aplicaciones. Esta versión todavía no está firmada con un
   certificado de Apple, así que la primera vez macOS la bloquea:
   - **macOS 15 o superior:** aparece un aviso de que no se pudo verificar la app. Pulsa
     **Listo**, abre **Ajustes del Sistema > Privacidad y seguridad**, baja hasta el mensaje
     sobre ReviewLens y pulsa **Abrir igualmente**. Confirma con tu contraseña.
   - **macOS 14 o anterior:** haz clic derecho sobre ReviewLens en Aplicaciones, elige
     **Abrir** y confirma.

   Solo hace falta la primera vez. Si prefieres la terminal, esto hace lo mismo:

   ```bash
   xattr -dr com.apple.quarantine /Applications/ReviewLens.app
   ```

Para verificar que el archivo no cambió en el camino, compara su huella con la del archivo
`.sha256` que viene junto al `.dmg`:

```bash
shasum -a 256 ~/Downloads/ReviewLens-*-mac-universal.dmg
```

## 2. Configuración guiada

Al abrirla por primera vez, ReviewLens te guía en cuatro pasos y verifica cada uno solo
cuando vuelves a la ventana:

| Paso | Qué hace | Qué necesitas |
| --- | --- | --- |
| Git | Instala las herramientas de línea de comandos de Xcode. | Aceptar el instalador de Apple. |
| GitHub CLI | Instala `gh` con Homebrew. | [Homebrew](https://brew.sh). |
| Cuenta de GitHub | Abre `gh auth login` en el navegador. | Tu cuenta de trabajo. Si la organización usa SSO, autoriza también el acceso a la organización. |
| Tu agente | Instala e inicia sesión en Claude Code o Codex. | Node.js (`brew install node`) y una suscripción al agente. |

Cada botón abre la Terminal con el comando listo; ReviewLens nunca ejecuta instalaciones por
su cuenta ni guarda contraseñas o tokens. Puedes repetir la guía desde **Configuración >
Configuración guiada**.

## 3. Primer PR

1. En el inicio, abre un PR desde la bandeja o pega su URL.
2. La primera vez en un repositorio, vincula tu clon local cuando la app lo pida: así el
   agente ve el código completo y no solo el diff.
3. Pulsa **Analizar**. El análisis tarda unos minutos según el tamaño del PR.

La guía de uso completa está en [guia.md](guia.md).

## Qué sale de tu equipo

- **GitHub:** ReviewLens lee PRs y publica tus comentarios a través de `gh`, con tu cuenta.
- **Agente:** el código del PR que se analiza se envía al proveedor del agente que elijas
  (Anthropic para Claude Code, OpenAI para Codex), con tu suscripción. Usa el agente que tu
  equipo tenga aprobado para el código de la empresa.
- El agente corre en modo de solo lectura: solo lee la copia del PR que prepara ReviewLens,
  sin escribir archivos ni usar la red por su cuenta.

## Problemas frecuentes

| Síntoma | Solución |
| --- | --- |
| "No se puede abrir porque Apple no puede verificar..." | Sigue el paso 2 de la instalación. |
| La Terminal dice `brew: command not found` | Instala Homebrew desde [brew.sh](https://brew.sh) y repite el paso. |
| La Terminal dice `npm: command not found` | Ejecuta `brew install node` y repite el paso del agente. |
| GitHub responde 404 en repos de la empresa | La sesión de `gh` no tiene autorizado el SSO: ejecuta `gh auth refresh -h github.com` y autoriza la organización. |
| Codex dice que no hay sesión | Ejecuta `codex logout` y luego `codex login --device-auth`. |

## Desinstalar

Borra **ReviewLens** de Aplicaciones. Para borrar también los datos locales (análisis,
borradores y preferencias):

```bash
rm -rf ~/Library/Application\ Support/dev.reviewlens.desktop ~/Library/WebKit/dev.reviewlens.desktop
```
