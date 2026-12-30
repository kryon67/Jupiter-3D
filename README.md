<p align="center"><img src="assets/portada.png" width="200" alt="Júpiter 3D"></p>

# Júpiter 3D

Editor para modelar y animar en 3D desde el celular, con un servidor MCP propio para que una IA construya contigo.

**[Descargar el APK](https://github.com/kryon67/Jupiter-3D/releases/latest)** (Android 8 o más nuevo, 32 y 64 bits)

## Qué hace

- Empieza con una escena vacía, un muñeco, R6 o R15, o importa un GLB.
- Modela, esculpe, pinta, pon texturas, efectos y luces.
- Anima con línea de tiempo y cuadros clave.
- Exporta a GLB o a RBXM para usarlo en Roblox, por ejemplo con [Júpiter Studio](https://github.com/kryon67/Jupiter).

## Conectar una IA

1. En la app toca **AI** y luego **Copy link**.
2. Pega ese enlace en tu IA como conector personalizado, sin autenticación.
3. Aprueba la conexión cuando la app te avise.

El enlace es privado: quien lo tenga puede pedir entrar a tu proyecto. Si se filtra, toca **New link**.

El servidor está en [`mcp`](mcp). Se puede correr solo con `cd mcp && npm install && npm start`, o dentro de otro servidor de Node con `relay.mjs`.

## Compilar

Cada cambio en `main` compila el APK con GitHub Actions y lo publica en Releases. Para que las versiones nuevas se instalen encima de la anterior, guarda la firma en el secreto `KEYSTORE_B64`.

## Créditos y licencia

Júpiter 3D es una versión modificada de **[RuForma Studio](https://github.com/imnotnathan99-dev/RuForma-Studio) 1.0.36**, creado por [@imnotnathan99](https://github.com/imnotnathan99-dev) (IMO). Cambios desde el 30 de diciembre de 2026: nombre, ícono y colores, servidor MCP para Node, sin donaciones, sin conteo de visitas, sin envío a IMO Studio y sin actualización obligatoria.

Licencia [GNU GPL v3](LICENSE), igual que el original. Créditos de [modelos](assets/rigs/CREDITS.md) y [sonidos](assets/SOUNDS.md). El modelo "Crash Dummy" de robomax es CC BY-NC 4.0: solo para uso no comercial.
