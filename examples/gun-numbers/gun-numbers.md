# Which number each gun plays

`gun-numbers.json` is a pack for finding out which guns share a sound. Every shot that can be changed on its own plays a number in tones instead. Guns on the same line of the list play the same number, because the game has one sound for all of them: change one, and you change them all.

Count the tones to get the number:

- a **low, long** tone is ten
- a **middle** tone is five
- a **high, short** tone is one

So 17 is low, middle, high, high.

To try it, close the game and run this from the project folder:

```
soundsmith build examples/gun-numbers/gun-numbers.json
soundsmith install
```

Then start GTA V, or join a FiveM server that lets you have the guns you want to hear, and fire single shots. `soundsmith restore` brings the original sounds back.

If a gun plays another number than the list, the game has probably changed since the list was made. Please [open an issue](https://github.com/cduke0/soundsmith/issues) with the gun and the number.

`1.wav` to `26.wav` are plain tones made for this project: mono, 16 bit, 24 kHz. Like the rest of it, they are under the [MIT licence](../../LICENSE).

| Number | Guns |
|---|---|
| 1 | Assault SMG |
| 2 | Flare Gun, Pistol, Pistol Mk II, Machine Pistol |
| 3 | Micro SMG |
| 4 | Mini SMG |
| 5 | SMG, SMG Mk II |
| 6 | Advanced Rifle |
| 7 | Carbine Rifle, Carbine Rifle Mk II |
| 8 | Compact Rifle |
| 9 | AP Pistol, Vintage Pistol, Bullpup Shotgun |
| 10 | Double Barrel Shotgun |
| 11 | Assault Rifle, Assault Rifle Mk II, Bullpup Rifle, Bullpup Rifle Mk II, Marksman Rifle, Marksman Rifle Mk II |
| 12 | Special Carbine, Special Carbine Mk II, Combat MG, Combat MG Mk II |
| 13 | Gusenberg Sweeper, MG |
| 14 | Combat Pistol |
| 15 | Marksman Pistol |
| 16 | Ceramic Pistol, Heavy Pistol, Pistol .50, SNS Pistol, SNS Pistol Mk II |
| 17 | Stun Gun, Stun Gun (Online) |
| 18 | Assault Shotgun |
| 19 | Combat Shotgun |
| 20 | Heavy Shotgun, Pump Shotgun, Pump Shotgun Mk II, Sawed-Off Shotgun |
| 21 | Heavy Sniper, Heavy Sniper Mk II |
| 22 | Musket, Sniper Rifle |
| 23 | Firework Launcher |
| 24 | Grenade Launcher |
| 25 | Homing Launcher, RPG |
| 26 | Coil Railgun, Railgun |

## Guns with no number

A pack cannot change the main shot of these on its own. With this pack they play their own sound or nothing.

Double-Action Revolver, Heavy Revolver, Heavy Revolver Mk II, Navy Revolver, Perico Pistol, Up-n-Atomizer, WM 29 Pistol, Combat PDW, Tactical SMG, Battle Rifle, El Strickler, Heavy Rifle, Military Rifle, Service Carbine, Sweeper Shotgun, Precision Rifle, Unholy Hellbringer, Compact EMP Launcher, Compact Grenade Launcher, Minigun, Snowball Launcher, Widowmaker
