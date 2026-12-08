# Sunrise Zoom

Sunrise Zoom adds smooth, adjustable zoom to Sunrise. Choose the way you want to activate it:

- **Spyglass:** replace the spyglass's usual magnification while keeping its normal controls and overlay.
- **Hold a key:** zoom without a spyglass using a rebindable key (default: `C`).

Set a separate magnification for each mode, along with the transition duration, in **Options → Mods → Sunrise Zoom**. The zoom eases in while active and eases back out when released. In key mode, looking around also slows in step with the zoom and returns smoothly to normal when you release the key.

Enable **Scroll to adjust zoom** to use the mouse wheel while zooming: scroll up to magnify further or down to reduce magnification. It works while scoped with the spyglass in both modes, and while holding the zoom key in key mode. Wheel input is consumed while zooming so the hotbar does not move, and the adjustment resets when zoom ends. This option is off by default.

## Multiplayer

Sunrise Zoom runs on your client. You do not need to install it on a world or server, and server owners do not control its settings. Follow the server's rules about zoom and client modifications.

## Documentation

- [Development guide](docs/development.md)
- [Architecture notes](docs/architecture.md)
- [Contributing](CONTRIBUTING.md)

## License

Code and documentation: [PolyForm Noncommercial License 1.0.0](LICENSE).
