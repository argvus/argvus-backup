---
title: ARGVUS Backup
description: Sao lưu và khôi phục tệp của bạn bằng restic, trong cửa sổ hoặc trong terminal.
---

# ARGVUS Backup

ARGVUS Backup sao lưu các tệp bạn chọn và khôi phục chúng khi bạn cần. Nó dùng [restic](https://restic.net/) làm bộ máy: mã hóa và loại bỏ trùng lặp do restic thực hiện, nên ARGVUS Backup không có định dạng sao lưu riêng. Nó có một cửa sổ (GTK 4), một giao diện terminal (Ratatui) và một lớp phủ nhanh, và cả ba đều hiển thị cùng các hồ sơ và cùng các bản sao lưu.

ARGVUS Backup là một dự án độc lập. Nó hoạt động mà không cần máy tính để bàn ARGVUS. Khi gói `argvus` được cài, `argvus backup` cũng chạy nó, và lựa chọn cửa sổ hay terminal theo Trung tâm điều khiển ARGVUS.

```bash
argvus-backup                  # cửa sổ; nếu không có màn hình thì dùng giao diện terminal
argvus-backup --gui            # cửa sổ
argvus-backup --tui            # giao diện terminal
argvus-backup quick            # lớp phủ nhỏ để bắt đầu sao lưu
argvus-backup presets          # liệt kê các hồ sơ
argvus-backup run home         # sao lưu hồ sơ "home" ngay bây giờ
argvus-backup status           # lần sao lưu gần nhất và lần chạy tiếp theo của mỗi hồ sơ
```

## Hồ sơ

**Hồ sơ** quy định cần sao lưu gì, lưu ở đâu, chạy khi nào và giữ các bản cũ trong bao lâu. ARGVUS Backup có năm hồ sơ tích hợp sẵn:

| Hồ sơ | Bao gồm |
|---|---|
| Full HOME | Toàn bộ thư mục home của bạn |
| Essentials | Tài liệu, Hình ảnh, Video và Âm nhạc |
| Settings | `~/.config`, `~/.local/share` và các dotfiles của bạn |
| Development | `~/Projects`, không gồm thư mục `target` và `node_modules` |
| Keys and access | `~/.ssh` và `~/.gnupg` |

Hồ sơ tích hợp sẵn vẫn xuất hiện trong danh sách cho đến khi bạn lưu nó. Lưu hoặc nhân bản sẽ ghi một tệp vào cấu hình của bạn; hồ sơ đã lưu với cùng mã định danh sẽ thay thế hồ sơ tích hợp sẵn. Không thể xóa hồ sơ tích hợp sẵn: hãy nhân bản nó để tạo hồ sơ riêng. **Xóa một hồ sơ không bao giờ xóa các bản sao lưu của nó**; chúng vẫn nằm trong kho lưu trữ.

Trong trình chỉnh sửa hồ sơ, bạn thiết lập:

- **Bao gồm**: thư mục và nguồn như `~/thư-mục`, `/đường-dẫn`, `home`, `dotfiles` hoặc `xdg:documents`.
- **Loại trừ**: mẫu như `*.tmp`, `~/Videos/raw` hoặc `node_modules`.
- **Loại trừ mặc định**: công tắc cho các mục loại trừ được mô tả bên dưới.
- **Đích**, **Lịch** và **Lưu giữ**.

Các mục loại trừ mặc định gồm: `~/.cache`, thùng rác của máy tính, các thư mục `node_modules`, các thư mục `target` của Rust, thư viện trò chơi Steam (`steamapps`), các điểm gắn kết FUSE như ổ ARGVUS Connect, và chính đích sao lưu khi nó nằm trong một thư mục được sao lưu. Mỗi mục, trừ chính đích sao lưu, có thể tắt riêng cho từng hồ sơ; đích luôn bị loại trừ để kho không tự sao lưu chính nó. Trình chỉnh sửa đo kích thước một hồ sơ khi bạn yêu cầu (Enter trong giao diện terminal), để bạn biết một lần chạy sẽ đọc những gì.

## Đích

Đích của một hồ sơ chứa một kho restic. Có hai loại:

- **Thư mục hoặc ổ đĩa ngoài**: một thư mục cục bộ. Với thư mục nằm trên ổ đĩa ngoài, ARGVUS Backup ghi nhận hệ thống tệp của ổ đó khi bạn chọn đích, và mỗi lần chạy kiểm tra rằng đúng ổ đó đang được gắn. Nếu ổ không được kết nối, hồ sơ hiển thị "Disk not connected" và lần chạy dừng lại. Kho không bao giờ được tạo trên nhầm ổ.
- **Máy chủ (SFTP)**: `người-dùng@máy-chủ:/thư-mục`, hoặc `người-dùng@máy-chủ:2222:/thư-mục` có cổng. ARGVUS Backup chạy `ssh` ở chế độ hàng loạt, chế độ này không bao giờ hỏi. Khóa SSH phải được nạp sẵn vào `ssh-agent`, và khóa máy chủ phải đã được biết trước. Nếu không, lần chạy thất bại ngay lập tức.

Khi nguồn và đích nằm trên cùng một ổ đĩa, ARGVUS Backup cảnh báo, vì bản sao trên ổ đó sẽ mất cùng với bản gốc nếu ổ đĩa hỏng.

Trước khi dùng một đích, ARGVUS Backup đo hồ sơ (có thể hủy phép đo) và hiển thị kích thước ước tính cùng số tệp của lần sao lưu đầu tiên, dung lượng trống ở đích và các cảnh báo. Nó cảnh báo khi lần sao lưu đầu tiên không đủ chỗ, và khi đích nằm trên cùng ổ đĩa với các tệp. Cảnh báo cùng ổ đĩa được lặp lại khi bạn tạo kho, còn `run` trên dòng lệnh chỉ in cảnh báo đó, nên các lần sao lưu theo lịch vẫn chạy. Dung lượng trống của máy chủ SFTP hoặc của ổ đĩa không kết nối là không biết được. Đích chỉ được dùng sau khi bạn chọn **Dùng đích này**; khi có cảnh báo, tiêu điểm nằm ở **Hủy**. Kích thước là ước tính tối đa cho lần sao lưu đầu tiên; các lần sau chỉ lưu phần thay đổi.

Một đích cục bộ là một trong các thư mục cần sao lưu, hoặc chứa một thư mục đó, sẽ bị từ chối khi bạn lưu hồ sơ, tạo kho và chạy sao lưu. Kho đã nằm ở vị trí như vậy vẫn có thể đọc và khôi phục.

## Mật khẩu kho

Khi tạo kho, mật khẩu được hỏi hai lần, sau đó hiển thị cảnh báo: mật khẩu mã hóa mọi bản sao lưu, và nếu bạn làm mất nó, không ai có thể khôi phục các bản sao lưu, cả ARGVUS lẫn restic. Hãy ghi lại ở nơi an toàn.

- Mật khẩu chỉ được lưu trong **Secret Service** (vòng khóa của bạn, ví dụ GNOME Keyring hoặc KWallet), và được truyền cho restic qua môi trường.
- Mật khẩu không bao giờ xuất hiện trong tệp hồ sơ, `config.toml`, lịch sử, nhật ký hoặc dòng lệnh.
- Các hồ sơ dùng cùng một kho sẽ chia sẻ mật khẩu của kho đó.
- Nếu không truy cập được Secret Service, ARGVUS Backup không đọc được mật khẩu, và kho hiển thị là chưa được thiết lập.

Khi kết nối tới một kho đã có, mật khẩu cũng được hỏi theo cách tương tự.

## Sao lưu

Bạn có thể bắt đầu sao lưu bằng **Ctrl+R** trong cửa sổ, phím `r` ở trang Tổng quan của giao diện terminal, phím Enter trong lớp phủ nhanh, hoặc từ dòng lệnh:

```bash
argvus-backup run home                # sao lưu ngay
argvus-backup run home --dry-run      # đọc mọi thứ và báo cáo, không lưu gì
```

Lần chạy thử không được ghi vào lịch sử. Khi một bản sao lưu đang chạy, cửa sổ và giao diện terminal hiển thị tiến trình, và phím `s` trong giao diện terminal sẽ hỏi có muốn dừng không. Trên dòng lệnh, Ctrl+C sẽ dừng nó.

Mỗi lần chạy kết thúc với một trong các kết quả sau:

- **Thành công**: mọi tệp đã được lưu.
- **Chưa đầy đủ**: một ảnh chụp đã được lưu, nhưng một số tệp không đọc được. Dòng lệnh thoát với mã 3, và một thông báo được gửi.
- **Đã hủy**: bạn đã dừng lần chạy. Dòng lệnh thoát với mã 130.
- **Thất bại**: lần chạy không hoàn tất. Một thông báo được gửi.

Hai thao tác trên cùng một kho không thể chạy đồng thời. Một lần sao lưu, khôi phục hoặc lưu giữ bắt đầu từ cửa sổ khác, giao diện terminal, lớp phủ nhanh hoặc bộ hẹn giờ sẽ bị từ chối khi một thao tác khác đang giữ kho.

## Khôi phục

Khôi phục duyệt các ảnh chụp của một hồ sơ: bạn chọn một ảnh chụp, vào các thư mục của nó, đánh dấu các tệp cần thiết, rồi khôi phục các mục đã đánh dấu hoặc tất cả. Đích khôi phục là một trong các lựa chọn sau:

- **Vào thư mục mới** (mặc định): các tệp được đưa vào một thư mục mới trong thư mục home của bạn, tên là `Restored` kèm ngày và giờ. Bạn có thể đổi thư mục. Các tệp hiện tại của bạn không bị động đến.
- **Ghi đè lên tệp gốc**: phiên bản sao lưu thay thế các tệp tại chỗ. Các tệp đã thay đổi kể từ ảnh chụp sẽ bị thay thế, và việc này không thể hoàn tác. ARGVUS Backup hỏi xác nhận trước, và nút **Hủy** có tiêu điểm.

Khôi phục từ dòng lệnh:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # ghi đè lên tệp gốc, hỏi trước
```

Ảnh chụp có thể là mã định danh, mã định danh ngắn hoặc `latest`. `--preset` giới hạn việc tìm kiếm trong một hồ sơ; nếu bỏ qua, tất cả hồ sơ sẽ được tìm. `--include` chỉ khôi phục đường dẫn đó, và có thể lặp lại. `--target /` khôi phục ghi đè lên tệp gốc và hỏi trước. Dùng `--yes` để bỏ qua câu hỏi. Như trợ giúp của dòng lệnh đã nêu, nên dùng một thư mục mới hoặc trống làm đích.

## Lưu giữ

Lưu giữ quyết định số ảnh chụp cũ được giữ lại. Tính năng này **tắt theo mặc định**, nên không có gì bị xóa cho đến khi bạn bật nó. Khi bật, giá trị mặc định giữ 7 ảnh chụp hằng ngày, 4 hằng tuần và 6 hằng tháng, và bạn có thể đổi từng con số. Ít nhất một con số phải lớn hơn không.

Khi bạn tự chạy lưu giữ, ARGVUS Backup trước tiên hiển thị **bản xem trước** các ảnh chụp sẽ bị xóa và sẽ được giữ, rồi hỏi xác nhận trước khi xóa bất cứ thứ gì. Một bản sao lưu theo lịch áp dụng lưu giữ sau một lần chạy thành công, không có xem trước, và chỉ khi lưu giữ được bật cho hồ sơ đó.

## Lịch

Một hồ sơ có thể chạy theo lịch: mỗi ngày lúc 03:00, mỗi Chủ nhật lúc 03:00, mỗi giờ, hoặc theo biểu thức lịch systemd tùy chỉnh, như `Mon..Fri 18:00`.

Lịch dùng **bộ hẹn giờ người dùng systemd**; không cần quyền root:

- Mỗi hồ sơ được lập lịch có một bộ hẹn giờ, `argvus-backup@<hồ-sơ>.timer`, với `Persistent=true`. Một lần chạy bị bỏ lỡ khi máy tính tắt sẽ diễn ra lần khởi động tiếp theo. Mỗi lần chạy có độ trễ ngẫu nhiên tối đa năm phút.
- Bản thân lịch là một tệp drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<hồ-sơ>.timer.d/schedule.conf`, được ghi khi bạn lưu lịch. Chính gói này không ghi gì vào thư mục home của bạn.
- Các bản sao lưu theo lịch chạy với độ ưu tiên CPU thấp và độ ưu tiên đĩa là nhàn rỗi, để không làm chậm phiên làm việc.
- Bộ hẹn giờ kiểm tra `argvus-backup-check.timer` chạy `argvus-backup status --notify` mười phút sau khi trình quản lý người dùng khởi động, rồi cứ sáu giờ một lần. Nó được bật khi có ít nhất một hồ sơ được lập lịch. Nó cảnh báo các bản sao lưu quá hạn: một hồ sơ được lập lịch có bản sao lưu thành công gần nhất cũ hơn một khoảng lịch của nó cộng thêm biên hai giờ.

ARGVUS Backup gửi thông báo máy tính khi một lần chạy theo lịch hoặc chạy thủ công **thất bại**, kết thúc **chưa đầy đủ**, hoặc khi một bản sao lưu theo lịch **quá hạn**. Các lần chạy thành công không gây tiếng động; kết quả của chúng nằm trong lịch sử. Hãy tắt thông báo trong **Cài đặt** nếu bạn không muốn nhận.

Một hồ sơ được nhập không tự bắt đầu lịch: lịch của nó vẫn tắt cho đến khi bạn bật.

## Nhập và xuất hồ sơ

Để **xuất** một hồ sơ, dùng phím `e` trong giao diện terminal (tên tệp gợi ý là `~/<mã-định-danh>.toml`), hoặc **Xuất** trong cửa sổ. Bản xuất là một tệp TOML đơn giản chứa nguồn, mục loại trừ, đích và lịch của hồ sơ.

Để **nhập** một hồ sơ, dùng phím `i` trong giao diện terminal, hoặc **Nhập** trong cửa sổ. ARGVUS Backup đọc và kiểm tra tệp, sau đó hiển thị bản xem trước gồm tên, nguồn và đích. Không có gì được lưu cho đến khi bạn xác nhận. Nếu đã có một hồ sơ cùng mã định danh, hồ sơ được nhập sẽ nhận mã định danh mới. Việc nhập không bao giờ mang theo mật khẩu: một tệp chứa khóa giống mật khẩu sẽ bị từ chối.

## Lịch sử

Mọi bản sao lưu và khôi phục đều được ghi lại, bất kể kết quả. Lịch sử được lưu trong `$XDG_STATE_HOME/argvus/backup/history/`, với một tệp cho mỗi hồ sơ (`<hồ-sơ>.jsonl`). Các lần chạy thử không được ghi. Ở trang **Lịch sử**, chọn một lần chạy để xem thời điểm bắt đầu, thời lượng, kết quả, số lượng và kích thước tệp, ảnh chụp và các lỗi nếu có.

## Cửa sổ

Cửa sổ có năm trang: **Tổng quan**, **Hồ sơ**, **Khôi phục**, **Lịch sử** và **Cài đặt**. Trang Tổng quan hiển thị hồ sơ được chọn cùng đích, trạng thái kho, lần sao lưu gần nhất, lần sao lưu tiếp theo và dung lượng đang dùng. Dòng **Kích thước ước tính** trong Tổng quan được đo ở nền và hiển thị dung lượng trống ở đích; trước lần sao lưu thành công đầu tiên, nó cảnh báo nếu kích thước không đủ chỗ. Khi đang đo, dòng hiển thị **Đang đo…** hoặc kích thước của lần sao lưu thành công gần nhất. Hồ sơ không có đích cũng hiển thị dòng này, để giúp bạn chọn ổ đĩa.

| Phím | Hành động |
|---|---|
| Alt + 1 đến 5 | Chuyển tới trang có số đó |
| Ctrl+R | Bắt đầu sao lưu hồ sơ đang chọn |
| Ctrl+S | Lưu hồ sơ đang chỉnh sửa |
| Esc | Quay lại; ở trang Tổng quan, đóng cửa sổ |
| Ctrl+Q | Đóng cửa sổ |

Đóng cửa sổ khi một thao tác dài đang chạy sẽ hỏi xác nhận trước, và dừng thao tác trước khi đóng.

## Giao diện terminal

Khởi chạy bằng `argvus-backup --tui`. Giao diện có cùng năm trang; chuyển giữa chúng bằng Tab, Shift+Tab hoặc các phím 1 đến 5.

| Phím | Hành động |
|---|---|
| ↑ ↓, j k | Di chuyển lựa chọn |
| Home, End, PgUp, PgDn | Đến dòng đầu hoặc dòng cuối, hoặc cuộn mười dòng |
| Enter | Kích hoạt dòng được chọn |
| Esc | Quay lại |
| ? | Hiển thị tất cả phím |
| q, Ctrl+C | Thoát |
| r | Tổng quan: bắt đầu sao lưu |
| s | Dừng bản sao lưu đang chạy (hỏi trước) |
| u | Hồ sơ: dùng hồ sơ được chọn trong Tổng quan |
| n | Hồ sơ: hồ sơ mới |
| c | Hồ sơ: nhân bản hồ sơ được chọn |
| r | Hồ sơ: đổi tên hồ sơ được chọn |
| d | Hồ sơ: xóa một hồ sơ đã lưu (hỏi trước); trong trình chỉnh sửa, gỡ mục được chọn |
| e | Hồ sơ: xuất hồ sơ được chọn |
| i | Hồ sơ: nhập một tệp hồ sơ |
| Space | Khôi phục: đánh dấu hoặc bỏ đánh dấu một mục |
| r | Khôi phục: khôi phục các mục đã đánh dấu, hoặc mục được chọn |
| a | Khôi phục: khôi phục toàn bộ nội dung ảnh chụp |
| l | Khôi phục: tải lại các ảnh chụp |
| Backspace, Trái | Khôi phục: lên một thư mục |
| Ctrl+S | Trình chỉnh sửa: lưu hồ sơ |

Enter trên một dòng của Lịch sử hiển thị chi tiết của lần chạy đó.

## Lớp phủ nhanh

`argvus-backup quick` mở một lớp phủ nhỏ, cũng có sẵn như hành động máy tính **Sao lưu nhanh**. Nó liệt kê các hồ sơ có đích, cùng trạng thái của từng kho. Chọn một hồ sơ bằng phím mũi tên rồi nhấn Enter: bản sao lưu bắt đầu và tiến trình được hiển thị. Esc đóng lớp phủ; khi một bản sao lưu đang chạy, lần nhấn Esc đầu tiên hỏi có muốn dừng không, và lần thứ hai thì dừng. Đóng lớp phủ sẽ dừng bản sao lưu mà nó đã khởi chạy. Trên trình hợp thành Wayland hỗ trợ layer-shell, lớp phủ nổi trên màn hình; nếu không, nó là một cửa sổ thông thường nhỏ.

## Chọn giao diện

Không có tùy chọn nào, `argvus-backup` chọn giao diện theo thứ tự sau:

1. Tùy chọn `--gui` hoặc `--tui`.
2. Khi ARGVUS được cài, lựa chọn trong Trung tâm điều khiển ARGVUS: Giao diện → Kiểu ứng dụng → Giao diện ứng dụng → ARGVUS Backup (hoặc `argvus control-center appearance backup`).
3. Khi không có ARGVUS, thiết lập `interface` trong `config.toml` (`gui` hoặc `tui`).
4. Cửa sổ nếu có màn hình (`WAYLAND_DISPLAY` hoặc `DISPLAY`), nếu không thì giao diện terminal.

Khi ARGVUS được cài, lựa chọn được chia sẻ với Trung tâm điều khiển, và trang **Cài đặt** cho biết điều đó. Khi ARGVUS ở chế độ cửa sổ nổi, cửa sổ sẽ mở thay vì giao diện terminal. Khi giao diện terminal được khởi chạy bên ngoài một terminal, chẳng hạn từ menu ứng dụng, ARGVUS Backup mở một cửa sổ terminal cho nó thông qua `argvus tui-terminal`; điều này cần gói `argvus`.

### Một cửa sổ

Mỗi giao diện chỉ mở một lần. Khi cửa sổ đã mở, chạy lại `argvus-backup` (hoặc `argvus-backup --gui`) sẽ đưa cửa sổ đó lên và Hyprland chuyển sang không gian làm việc chứa nó. Giao diện terminal hoạt động tương tự khi cửa sổ terminal của nó đã mở. Khóa khởi động trong `$XDG_RUNTIME_DIR` cũng ngăn hai lần khởi động liên tiếp nhanh mở hai cửa sổ terminal. Bên ngoài Hyprland, ARGVUS không thể tìm hoặc lấy tiêu điểm cửa sổ đang mở: khi đó cửa sổ dựa vào GApplication, thứ đưa cửa sổ đang mở lên trước, còn khóa chỉ bao phủ khoảnh khắc cửa sổ terminal khởi động. Giao diện terminal được khởi chạy trong một terminal đã có sẵn luôn chạy trong terminal đó. Lớp phủ nhanh có định danh riêng nên không bị ảnh hưởng.

## Cài đặt

Mở **Cài đặt** từ trang của nó trong cửa sổ hoặc giao diện terminal. Cài đặt chỉ được lưu vào `config.toml` khi bạn lưu chúng:

- **Giao diện**: cửa sổ hoặc giao diện terminal, dùng khi không có tùy chọn nào được đưa ra. Khi ARGVUS kiểm soát nó, mục này hiển thị là được chia sẻ với ARGVUS.
- **Thông báo**: có gửi thông báo máy tính cho các bản sao lưu thất bại, chưa đầy đủ và quá hạn hay không.

Trang này cũng hiển thị các thư mục của hồ sơ và lịch sử.

## Dữ liệu của bạn nằm ở đâu

```text
~/.config/argvus/backup/                 (hoặc $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          cài đặt, chỉ được ghi khi bạn lưu
└── presets/<id>.toml                    các hồ sơ đã lưu

~/.local/state/argvus/backup/            (hoặc $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   lịch sử các lần chạy, mỗi hồ sơ một tệp

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         lịch của một hồ sơ, nếu hồ sơ được lập lịch
$XDG_RUNTIME_DIR/argvus-backup/          khóa kho (nếu không có XDG_RUNTIME_DIR thì nằm trong thư mục trạng thái)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  khóa khởi động cửa sổ terminal (nếu không có XDG_RUNTIME_DIR thì nằm trong /tmp)
```

Bản thân kho nằm ở nơi bạn đã chọn: một thư mục, một ổ đĩa ngoài hoặc một máy chủ. Các bản sao lưu của bạn được lưu ở đó, không phải trong các thư mục này.

## Tham chiếu dòng lệnh

| Lệnh | Mục đích |
|---|---|
| `argvus-backup` | Mở giao diện được chọn bởi tùy chọn hoặc cài đặt |
| `argvus-backup --gui`, `--tui` | Mở cửa sổ hoặc giao diện terminal |
| `argvus-backup quick` | Mở lớp phủ nhanh |
| `argvus-backup presets [--json]` | Liệt kê các hồ sơ: mã định danh, tên, đích và lịch |
| `argvus-backup run HỒ-SƠ [--dry-run]` | Sao lưu một hồ sơ ngay; `--dry-run` không lưu gì |
| `argvus-backup snapshots HỒ-SƠ [--json]` | Liệt kê các ảnh chụp của một hồ sơ, mới nhất trước |
| `argvus-backup restore ẢNH-CHỤP --target THƯ-MỤC [--preset HỒ-SƠ] [--include ĐƯỜNG-DẪN]... [--yes]` | Khôi phục một ảnh chụp, hoặc một phần của nó, vào một thư mục |
| `argvus-backup status [--json] [--notify]` | Hiển thị lần sao lưu gần nhất của mỗi hồ sơ; `--notify` gửi một thông báo cho mỗi bản sao lưu quá hạn; `--json` thêm cho mỗi hồ sơ trường `estimated_bytes`, là kích thước mà lần sao lưu thành công gần nhất đã đọc, hoặc `null` |

`HỒ-SƠ` là mã định danh hoặc tên của hồ sơ. `ẢNH-CHỤP` là mã định danh, mã định danh ngắn hoặc `latest`. `--json` in cùng thông tin dưới dạng JSON, dành cho tập lệnh.

`argvus backup` chạy cùng lệnh với cùng đối số khi gói `argvus` được cài. Không có gói `argvus-backup`, lệnh dừng và hiển thị `sudo pacman -S argvus-backup`.

## Gói

Gói `argvus-backup` cài đặt:

- chương trình tại `/usr/lib/argvus/commands/backup`, kèm liên kết `/usr/bin/argvus-backup`;
- mục máy tính `org.argvus.Backup.desktop`, với các hành động **Mở trong terminal** và **Sao lưu nhanh**, cùng các biểu tượng của nó;
- các đơn vị người dùng systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` và `argvus-backup-check.timer`;
- các danh mục ngôn ngữ trong `/usr/share/argvus/i18n/`, với 18 ngôn ngữ.

Gói phụ thuộc vào `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` và `hicolor-icon-theme`. Tùy chọn: `argvus` (lệnh `argvus backup`, chủ đề và ngôn ngữ ARGVUS, và cửa sổ terminal cho giao diện terminal), `openssh` (đích SFTP), và `gnome-keyring` hoặc `kwallet` (nhà cung cấp Secret Service giữ mật khẩu kho). Cài đặt gói không bao giờ ghi vào thư mục home của bạn.

## Khắc phục sự cố

- **"Disk not connected"**: kết nối ổ đĩa ngoài chứa kho, rồi thử lại. ARGVUS Backup không bao giờ ghi lên ổ khác thay thế.
- **"Not set up"**: mật khẩu kho không có trong vòng khóa. Kết nối với kho đã có, hoặc tạo kho mới.
- **Lần chạy bị từ chối vì kho đang bận**: một bản sao lưu, khôi phục hoặc lưu giữ khác đang dùng kho. Hãy đợi nó kết thúc.
- **SFTP thất bại ngay**: kiểm tra khóa SSH đã được nạp vào `ssh-agent`, và kết nối một lần bằng `ssh người-dùng@máy-chủ` để chấp nhận khóa máy chủ.
- **Không có thông báo**: kiểm tra cài đặt **Thông báo**, và xem có dịch vụ thông báo nào đang chạy trong phiên làm việc của bạn không.
- **"Đích là một trong các thư mục cần sao lưu, hoặc chứa một thư mục đó"**: hãy chọn thư mục bên ngoài. Hồ sơ không thể lưu, và không có kho nào được tạo hoặc sao lưu, cho đến khi bạn làm vậy.
