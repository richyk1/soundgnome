# When the server is away

The web app keeps working when it can't reach the server, for example while the server restarts or you lose your connection. A message says so, and shrinks to a small **Offline** label.

| | Offline |
| --- | --- |
| Answers in **Data quality** | Kept, and sent when the server is back |
| Likes and dislikes | Kept, and sent when the server is back |
| Library pages you have opened before | Shown as you last saw them |
| The song that is playing | Plays on as far as it is loaded, then waits and picks up again |
| Other songs, downloads, uploads, search, editing and settings | Need the server |

The app asks the server every two seconds whether it is back, and at once when your device is online again or you return to the tab. Then it sends what is waiting, oldest first.

Every change is written down in the browser before it is sent, so closing the tab or refreshing loses nothing. A change whose reply got lost is sent again, which does no harm. If the server refuses one, a message says so.

Opening or refreshing the app while the server is away needs HTTPS (or `localhost`), because browsers only store apps from a secure address.
