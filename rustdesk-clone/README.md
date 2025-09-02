# RustDesk Clone - Remote Desktop Software

A feature-rich remote desktop software similar to RustDesk/AnyDesk with enterprise features.

## Features

### Core Features
- ✅ **Unlimited Concurrent Connections** - No artificial limits on simultaneous connections
- ✅ **Two-Factor Authentication (2FA)** - TOTP-based 2FA for enhanced security
- ✅ **Web Console** - Modern web interface for management and monitoring
- ✅ **Address Book** - Save and organize frequently accessed devices
- ✅ **Audit Log** - Comprehensive logging of all activities
- ✅ **ID Change Capability** - Change device IDs when needed
- ✅ **Access Control** - Fine-grained permission management
- ✅ **Centralized Settings** - Manage all settings from a central location
- ✅ **Distributed Relay Servers** - Multiple relay servers for load balancing
- ✅ **Custom Client Generator** - Generate customized clients with pre-configured settings
- ✅ **WebSocket Support** - Real-time communication using WebSockets

### Additional Features
- Screen sharing with multiple codec support (H264, H265, VP8, VP9)
- Remote control (mouse and keyboard)
- File transfer with progress tracking
- Clipboard synchronization
- Audio streaming support
- Session recording capabilities
- Multi-monitor support
- Cross-platform support (Windows, macOS, Linux)

## Architecture

The system consists of several components:

1. **Server** - Main server handling authentication, session management, and coordination
2. **Relay Servers** - Distributed relay servers for NAT traversal
3. **Client** - Desktop application for remote access
4. **Web Console** - Web-based management interface
5. **Client Generator** - Tool to create customized client packages

## Quick Start

### Using Docker Compose

1. Clone the repository:
```bash
git clone <repository-url>
cd rustdesk-clone
```

2. Set up environment variables:
```bash
cp .env.example .env
# Edit .env and set JWT_SECRET and other variables
```

3. Start the services:
```bash
docker-compose up -d
```

4. Access the web console at http://localhost:8080

### Manual Installation

#### Prerequisites
- Rust 1.75 or later
- PostgreSQL 13 or later
- Node.js 18+ (for web console)

#### Server Setup

1. Set up the database:
```bash
createdb rustdesk
cd server
sqlx migrate run
```

2. Configure the server:
```bash
cp config.example.toml config.toml
# Edit config.toml with your settings
```

3. Build and run:
```bash
cargo build --release
./target/release/rustdesk-server
```

#### Client Setup

1. Build the client:
```bash
cd client
cargo build --release
```

2. Run the client:
```bash
# Service mode (accept connections)
./target/release/rustdesk-client service --server localhost:21117

# Connect to a device
./target/release/rustdesk-client connect <device-id> --server localhost:21117
```

## Configuration

### Server Configuration

The server configuration is stored in `config.toml`:

```toml
server_id = "main-server"
name = "RustDesk Clone Server"
host = "0.0.0.0"
port = 21116
websocket_port = 21117
relay_port = 21118
database_url = "postgres://rustdesk:password@localhost/rustdesk"
jwt_secret = "your-secret-key"
max_connections = 1000
enable_2fa = true
enable_relay = true

[centralized_settings]
default_permissions = ["view", "control"]
allow_anonymous = false
require_approval = false
session_timeout = 30
max_file_size = 104857600  # 100MB

[centralized_settings.video_quality]
default_fps = 30
default_quality = 80
max_resolution = [1920, 1080]
enable_hardware_encoding = true

[centralized_settings.security_settings]
enable_encryption = true
min_password_length = 8
require_special_chars = true
max_login_attempts = 5
lockout_duration = 15

[[relay_servers]]
id = "relay-1"
host = "relay1.example.com"
port = 21118
region = "us-east"
capacity = 100
priority = 1
```

### Client Configuration

Client configuration is stored in `~/.rustdesk-clone/config.toml`:

```toml
device_id = "unique-device-id"
device_name = "My Computer"
server_addresses = ["server.example.com:21117"]
auto_connect = true
save_credentials = false

[display_settings]
capture_cursor = true
show_remote_cursor = true
view_only = false
scale_mode = "Fit"
color_depth = 24

[input_settings]
swap_mouse_buttons = false
keyboard_layout = "us"
```

## API Documentation

### Authentication

#### Login
```
POST /api/auth/login
{
  "username": "user",
  "password": "password",
  "totp_code": "123456"  // Optional, required if 2FA is enabled
}
```

#### Register
```
POST /api/auth/register
{
  "username": "newuser",
  "email": "user@example.com",
  "password": "securepassword"
}
```

#### Enable 2FA
```
POST /api/auth/enable-2fa
Authorization: Bearer <token>
{
  "password": "currentpassword"
}
```

### Device Management

#### List Devices
```
GET /api/devices
Authorization: Bearer <token>
```

#### Change Device ID
```
POST /api/devices/:id/change-id
Authorization: Bearer <token>
{
  "new_id": "new-device-id"
}
```

### Address Book

#### List Entries
```
GET /api/address-book
Authorization: Bearer <token>
```

#### Add Entry
```
POST /api/address-book
Authorization: Bearer <token>
{
  "device_id": "device-123",
  "alias": "Office PC",
  "tags": ["work", "important"]
}
```

### Access Control

#### Grant Permission
```
POST /api/permissions
Authorization: Bearer <token>
{
  "user_id": "user-uuid",
  "device_id": "device-123",
  "permission_type": "FullControl",
  "expires_at": "2024-12-31T23:59:59Z"  // Optional
}
```

### Audit Log

#### Get Logs
```
GET /api/audit-log?limit=100&offset=0&event_type=login_success
Authorization: Bearer <token>
```

## WebSocket Protocol

The client communicates with the server using WebSocket with JSON messages:

### Connection
```json
{
  "type": "Connect",
  "device_id": "device-123",
  "device_name": "My Computer",
  "os": "Linux",
  "version": "0.1.0",
  "capabilities": ["screen_share", "file_transfer", "clipboard"]
}
```

### Screen Sharing
```json
{
  "type": "ScreenRequest",
  "quality": 80,
  "fps": 30,
  "enable_compression": true
}
```

### Input Control
```json
{
  "type": "MouseMove",
  "x": 100,
  "y": 200,
  "relative": false
}
```

## Custom Client Generation

Use the client generator tool to create customized clients:

```bash
cd tools/client-generator
cargo run -- \
  --server-url "https://your-server.com" \
  --company-name "Your Company" \
  --logo-path "/path/to/logo.png" \
  --output-dir ./output
```

## Security Considerations

1. **Encryption**: All connections are encrypted using TLS
2. **Authentication**: JWT-based authentication with optional 2FA
3. **Permission System**: Fine-grained access control
4. **Audit Logging**: All actions are logged for compliance
5. **Password Policy**: Configurable password requirements
6. **Rate Limiting**: Built-in protection against brute force attacks

## Development

### Building from Source

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Clone and build
git clone <repository-url>
cd rustdesk-clone
cargo build --release
```

### Running Tests

```bash
cargo test --workspace
```

### Contributing

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Add tests
5. Submit a pull request

## License

This project is licensed under the MIT License - see the LICENSE file for details.

## Acknowledgments

- Inspired by RustDesk and AnyDesk
- Built with Rust, Axum, and PostgreSQL
- Uses various open-source libraries (see Cargo.toml files)