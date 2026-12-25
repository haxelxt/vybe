package lab.vybe;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.TaskStackBuilder;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.service.notification.StatusBarNotification;

import java.util.HashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/** What was already read or announced, and the Android notifications for the rest. */
final class Notices {
    private static final String CHANNEL = "notes", READ = "read.", TOLD = "told.";

    private static SharedPreferences marks(Context context) {
        return context.getSharedPreferences("notices", Context.MODE_PRIVATE);
    }

    private static NotificationManager manager(Context context) {
        return context.getSystemService(NotificationManager.class);
    }

    // Totals start over after a block: the text tells old and new apart.
    private static int mark(Around.Chat chat) {
        return Objects.hash(chat.total(), chat.last().text());
    }

    private static boolean has(Context context, String kind, Around.Chat chat) {
        String key = kind + chat.id();
        SharedPreferences marks = marks(context);
        return marks.contains(key) && marks.getInt(key, 0) == mark(chat);
    }

    static boolean unread(Context context, Around.Chat chat) {
        return !chat.last().mine() && !has(context, READ, chat);
    }

    static void read(Context context, Around.Chat chat) {
        if (has(context, READ, chat)) return;
        marks(context).edit().putInt(READ + chat.id(), mark(chat)).apply();
        manager(context).cancel(chat.id(), 0);
    }

    /** Home shows every note and chat: nothing there needs a notification any more. */
    static void shown(Context context, List<Around.Chat> chats) {
        for (Around.Chat chat : chats) {
            if (!has(context, TOLD, chat)) tell(context, chat);
        }
        manager(context).cancelAll();
    }

    /** Nothing left to read, nor to remember. */
    static void clear(Context context) {
        manager(context).cancelAll();
        marks(context).edit().clear().commit();
    }

    /** Drops what belongs to conversations that no longer exist. */
    static void prune(Context context, List<Around.Chat> chats) {
        Set<String> known = new HashSet<>();
        for (Around.Chat chat : chats) {
            known.add(READ + chat.id());
            known.add(TOLD + chat.id());
        }
        Set<String> old = new HashSet<>(marks(context).getAll().keySet());
        old.removeAll(known);
        if (old.isEmpty()) return;
        SharedPreferences.Editor edit = marks(context).edit();
        for (String key : old) edit.remove(key);
        edit.apply();
    }

    static boolean needPermission(Context context) {
        return Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(
                Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED;
    }

    /** Called with fresh conversations while no screen is showing them. */
    static void update(Context context, List<Around.Chat> chats) {
        NotificationManager manager = manager(context);
        Set<String> waiting = new HashSet<>();
        for (Around.Chat chat : chats) if (unread(context, chat)) waiting.add(chat.id());
        for (StatusBarNotification old : manager.getActiveNotifications()) {
            if (!waiting.contains(old.getTag())) manager.cancel(old.getTag(), old.getId());
        }
        if (!manager.areNotificationsEnabled()) return;
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,
                context.getString(R.string.notices_channel), NotificationManager.IMPORTANCE_HIGH));
        for (Around.Chat chat : chats) {
            if (!waiting.contains(chat.id()) || has(context, TOLD, chat)) continue;
            manager.notify(chat.id(), 0, notification(context, chat));
            tell(context, chat);
        }
    }

    private static void tell(Context context, Around.Chat chat) {
        marks(context).edit().putInt(TOLD + chat.id(), mark(chat)).apply();
    }

    // The nickname stays hidden until the chat opens, as everywhere else.
    private static Notification notification(Context context, Around.Chat chat) {
        // Extras do not tell two pending intents apart, the address does.
        Intent talk = new Intent(context, Talk.class).putExtra(Talk.PERSON, chat.id())
                .setData(Uri.fromParts("vybe", chat.id(), null));
        PendingIntent open = TaskStackBuilder.create(context).addNextIntentWithParentStack(talk)
                .getPendingIntent(0, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        String text = chat.last().text();
        return new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.notice)
                .setColor(Look.DARK)
                .setContentTitle(chat.open() ? chat.name() : context.getString(R.string.note_received))
                .setContentText(text)
                .setStyle(new Notification.BigTextStyle().bigText(text))
                .setCategory(Notification.CATEGORY_MESSAGE)
                .setContentIntent(open)
                .setAutoCancel(true)
                .build();
    }
}
