# Backups and taking your data out

*Settings, Your data* has three ways for files to go in and out. All of them work on the device alone.

## Take everything out

One ZIP archive, not encrypted, that any computer can open:

- `activities.csv`: one line for each activity, with the name of its file
- `activities/`: every recording second by second, as FIT
- `health/`: one CSV table for each kind of measured value, and `sleep.csv`
- `diary.json`, `lists.json`, `settings.json`: what was entered by hand, and the settings

A single activity can be sent as FIT, TCX or GPX from its own page.

## Backup

One encrypted file, `paceborne-DATE.paceborne`. It holds the whole database.

- *Add what is missing here* keeps what is on the device and adds the rest.
- *Replace everything here* makes the device as it was when the backup was made.
- An older backup gets the tables of today. A newer one is refused until the app is updated.
- An error, a wrong password or a damaged file changes nothing.

There is no way to open a backup without its password.

## Several devices

*Your other devices* on the same page keeps a phone, a tablet and a computer the same. They meet in a folder that all
of them reach, or in your own account on a server ([SERVER.md](SERVER.md)). A phone needs the server.

- Every device writes files of its own there, `sync-DEVICE-NUMBER.paceborne`, and takes in those of the others. They
  are built like a backup, with the password that you give each device once.
- This happens every two minutes while the app is open and no recording is running.
- Activities, health values, diary, photos, routes, story and settings are shared. What only makes sense on one device
  stays there: sign-ins, passwords, sensors, the lock of the app.
- If two devices changed the same thing, the later change counts. A deletion is a change too.
- A device that joins later gives its activities and values to the others and takes over their settings and story.
- *Leave the others* ends it for one device. All data stays on it.

## The backup file

All numbers are little endian unless it says otherwise.

| Bytes | What |
|---|---|
| 8 | `PACEBRN1` |
| 4 | memory for Argon2id in KiB |
| 4 | passes |
| 4 | lanes |
| 16 | salt |
| 19 | start of the nonce |
| rest | blocks |

- The key has 32 bytes: Argon2id, version 0x13, of the password in UTF-8 and the salt.
- Each block holds 65536 bytes of content, the last one 0 to 65536, followed by a tag of 16 bytes.
- A block is sealed with XChaCha20-Poly1305. Its nonce is the 19 bytes from the head, the number of
  the block as 4 bytes in big endian, counted from 0, and one byte that is 1 for the last block and
  0 for all others. The 55 bytes of the head are the associated data of every block.
- The content of all blocks together is a gzip file of an SQLite database.
