# Your own server

The app is complete without a server. Those who want to share activities with friends or run a club can run a small
server for themselves. There is no public one, and the app talks to none until you enter an address.

It is one program with one file of data. A small computer at home is enough for a club.

## Start it

```sh
docker build -f crates/server/Dockerfile -t paceborne-server .
docker run -d --name paceborne-server --restart unless-stopped \
  -p 127.0.0.1:8080:8080 -v paceborne-data:/data \
  -e PACEBORNE_NAME="Harbour Runners" -e PACEBORNE_ADDRESS=https://run.example.org \
  paceborne-server
docker logs paceborne-server
```

The log shows a code. The first account needs it and is the owner of the server: in the app, *Friends*, *Use a server*.

Without Docker, take `paceborne-server` for Linux from the releases, or `cargo run --release -p paceborne-server`;
`--help` lists the settings.

| Setting | Meaning | Without it |
|---|---|---|
| `PACEBORNE_DATA` | folder for the data | `data` |
| `PACEBORNE_LISTEN` | address and port | `127.0.0.1:8080` |
| `PACEBORNE_NAME` | name that people see | `Paceborne` |
| `PACEBORNE_ADDRESS` | where people reach it | none |
| `PACEBORNE_OPEN` | `yes` lets everybody make an account | invitations only |
| `PACEBORNE_ROOM_MB` | room for the encrypted copies of one person | `200` |

## Put TLS in front of it

The server speaks plain HTTP, and the app refuses that outside your own network. Any proxy will do. With Caddy, which
gets the certificate by itself, `Caddyfile` is:

```
run.example.org {
	reverse_proxy 127.0.0.1:8080
}
```

## What the server knows

Only what people share, or send by a switch that says so:

- the name, the text and the picture of a profile; the password as a slow hash (Argon2id)
- shared activities with their way. Hidden places are cut out and hidden values left away **on the device**, before
  anything is sent. With them go the numbers of the missions of the story that were finished
- posts, comments, cheers and messages. Messages are not encrypted end to end: the owner of the server could read them
- steps, distance and effort of the week, when that is switched on
- a live position while it is on. It is deleted when it ends
- backups and the files that several devices of one person exchange, which the app encrypts before

It writes no address and no question to its log, loads nothing from other places and sends nothing anywhere.

## Who sees what

- An activity is shown to nobody until its owner says to whom: followers, a club, or everybody. *Everybody* means the
  people on the server and whoever has the link.
- An activity for everybody can be shown inside another web page: its menu gives the line to put there. The frame shows
  what the public page shows, loads nothing else and sets no cookie.
- Followers have to be let in, unless somebody switches that off.
- A block works in both directions and before all else.
- The shared heatmap shows a place only when at least three people who allowed it were there.
- The age group and sex of a profile are only used for groups in leaderboards. With few people in a group, others can
  guess who is in it.
- Reports go to the owner of the server, who can hide what was reported or close an account.

In *Friends*, *Account*, everybody can take out all their data or delete the account with all that belongs to it.

## Try it with made-up friends

```sh
PACEBORNE_DATA=/tmp/try cargo run -p paceborne-server
paceborne --sample --server http://127.0.0.1:8080 --code CODE
```

The code is in the first lines of the server. Five made-up people sign up, follow each other, start a club and share
runs on an island that does not exist.

## Copies

Stop the server and copy the folder of the data, or, while it runs:

```sh
sqlite3 server.db "VACUUM INTO 'copy.db'"
```

A new version changes an old file by itself. There is no way back to an older version.
