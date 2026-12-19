# GestorMedia

Antes de modificar la interfaz lee PRODUCT.md y DESIGN.md. La aplicación Windows 2.x se desarrolla en `crates/desktop`. El cliente Tauri 1.x se conserva como referencia y para compatibilidad de datos.

- Prueba los flujos con archivos ficticios en un directorio temporal. Nunca uses la colección personal para pruebas de escritura.
- Verifica la vista previa del renombrado, las rutas largas, los conflictos, los estados vacíos, la cuarentena y el foco de teclado.
- Comprueba capturas de la compilación real en ventana compacta y normal. Si un control queda fuera, corrígelo antes de entregar.
- Antes de publicar revisa la lista de archivos preparados. El repositorio público solo admite código, documentación y recursos necesarios. Mantén fuera instaladores, datos, rutas personales, registros y credenciales.
## Publicaciones

Sube cada mejora comprobada a GitHub. Agrupa los cambios intermedios para la web en entregas como 2.0.5, 2.1.0 y 2.1.5. Mantén el registro de cambios, archiva la versión pública anterior con su instalador verificado en GitHub Releases y comprueba el catálogo y la descarga de la nueva versión. El código público nunca debe incluir datos del usuario.
