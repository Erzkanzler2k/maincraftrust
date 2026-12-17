# LAN multiplayer — Spec

## net.rs (transport)
- Line-delimited JSON over TCP. Messages:
  ClientMsg: Hello{name}, Move{x,y,z,yaw,pitch}, Block{x,y,z,id}, Chat{text}, HitMob{idx,dmg}
  ServerMsg: Welcome{id,seed,time,dimension,spawn,edits,players}, Joined{id,name}, Left{id},
  Players{time,dimension,players}, Block{x,y,z,id}, Chat{from,text}, Mobs{list}
  NetPlayer{id,name,x,y,z,yaw,pitch}; NetMob{kind,x,y,z,yaw,health}.
- Host: TcpListener non-blocking on 0.0.0.0:preferred port (fallback next 10; 0 = ephemeral);
  one reader thread per peer feeding mpsc Inbound events; poll() accepts peers and returns
  HostEvent (Join/Block/Chat/HitMob/Left); direct write_all broadcasts; tracks peers + player
  positions (validated finite/range). local_ip via UDP connect trick; local_name from USER.
- Client: TcpStream::connect_timeout 3s, reader thread feeding ClientEvent channel;
  wait_welcome(timeout) buffers non-welcome msgs; send/poll; disconnected flag.
- Unit test: loopback host+client join, welcome, block, players broadcast.

## Renderer integration
- NetSession::{Host{host},Client{client,id}}; fields remote_players, chat_open/input/log,
  in_lan_menu, lan_addr (default 127.0.0.1:25565), lan_error, net_tick, mob_sync_tick, hud_vp.
- Menu: UiAction OpenLan/LanJoin/LanBack/ToggleLan; main menu MULTIPLAYER (LAN) button →
  build_lan_hud (address field, JOIN/BACK; text via on_text from winit KeyEvent.text; Enter/Esc/
  Backspace in on_key). Pause menu: OPEN TO LAN / CLOSE LAN button + LAN OPEN status line.
- join_lan(): connect+wait_welcome; fresh_world_in(), then new World with server seed/dim/time,
  apply edits via World::add_edit, spawn player, remote players, loading screen to game.
- toggle_lan(): Host::start(25565), toast + chat with ip:port, or close.
- update_net(dt) each frame when net active and not in menu/loading:
  * Host: poll events; Join → send Welcome (edits snapshot from world.edits + players) and
    Joined to others; Block → add_edit + broadcast_except; Chat → chat + broadcast; HitMob →
    damage self.mobs[idx]; Left → broadcast + chat. 12.5 Hz Players broadcast (local id 0 +
    peers, time, dimension), 8 Hz Mobs snapshot (health>0, kind.index, pos, yaw, health).
  * Client: poll ServerMsg → Players (time + remote list excluding own id), Block → add_edit,
    Chat → log, Mobs → rebuild self.mobs from snapshot; Disconnected → clear net/remote, toast.
    Sends Move 12.5 Hz.
- Client skips mobs::update_mobs AI, Overworld/Nether/End spawns, raids, random events, and
  saving (save_game_impl returns early); host/single-player unchanged.
- Player block break/place call net_block_changed (host broadcast / client send).
- Client melee hit sends HitMob{idx,dmg}; host applies damage.
- Chat: T opens input (on_key blocks movement while chat_open; on_text appends; Enter sends
  send_chat; Esc closes); log lines + input box drawn in build_hud; Hud name tags projected
  with stored hud_vp.
- Remote players rendered as skin-tiled humanoid boxes via append_remote_players.
- save_and_to_menu/fresh_world_in/load_slot_and_play clear net state; client never saves.
