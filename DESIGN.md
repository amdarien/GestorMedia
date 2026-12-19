# Interfaz de GestorMedia 2

El usuario debe poder contestar tres preguntas de un vistazo. ¿Dónde estoy? ¿Sobre qué carpeta trabajo? ¿Qué pasará al pulsar el botón principal?

## Composición

- Fondo grafito #101216, panel #191C22, línea #2B3038, texto secundario #A9B3BE y acción #6ADAD1 con texto oscuro. Reserva el rojo para riesgos y conflictos. Acompaña cada color de estado con palabras.
- Segoe UI para lectura y Semibold para títulos. Título de vista de 28 puntos lógicos o 22 en compacto, cuerpo de 15 y texto secundario de 13. Márgenes de 24 o 12, separación de 9 a 10 entre controles y radios de 12 a 14 en paneles.
- Una acción destacada por tarea. Agrupa el selector con su ruta. Los resultados largos usan filas y desplazamiento vertical. Evita encerrar cada elemento en un panel.
- Barra lateral con Configuración al pie. Con menos de 830 puntos de ancho o 610 de alto, usa el menú Secciones. Conserva el título visible. No dependas de una resolución concreta para envolver controles.
- Carteles reales cuando existan. Si faltan, usa iniciales o el título numérico. Ofrece una lista compacta y el mismo acceso a la ficha en ambas vistas.
- Objetivos de interacción preferiblemente de 32 puntos o más, foco visible y opciones operables con teclado. Transiciones breves de 140 ms que respetan Reducir movimiento.

## Comprobación de cada cambio

Revisa 560 × 530, 960 × 540 y 1100 × 720, además de escalado alto. Comprueba rutas largas, ausencia de conexión, unidad desconectada, biblioteca vacía y miles de archivos. Los errores explican la causa y el siguiente paso. Las tareas largas muestran actividad, progreso y cancelación cuando sea segura. Nunca muestres éxito antes de confirmar el resultado.

## Referencias

- [Microsoft Learn, diseño adaptable en Windows](https://learn.microsoft.com/en-us/windows/apps/design/layout/screen-sizes-and-breakpoints-for-responsive-design)
- [Microsoft Learn, botones y acciones](https://learn.microsoft.com/en-us/windows/apps/design/controls/buttons)
- [Nielsen Norman Group, heurísticas de usabilidad](https://www.nngroup.com/articles/ten-usability-heuristics/)
- [W3C, tamaño mínimo de objetivos](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html), como referencia de accesibilidad para el diseño nativo.
