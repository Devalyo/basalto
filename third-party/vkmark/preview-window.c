/* Basalto native comparison host, 2026-10-15; Basalt & Ember styling 2026-10-27.
 * Original integration source; project release-license decision remains pending.
 * Dynamically uses system GTK3/fontconfig; not linked into vkmark or basalto-core.
 */
#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <fontconfig/fontconfig.h>
#include <pango/pangofc-fontmap.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
#include <signal.h>
#include <sys/prctl.h>

static GtkWidget *status_label;
static gint64 live_started;

static void stop_preview(void) { gtk_main_quit(); }
static gboolean close_preview(GtkWidget *w, GdkEvent *e, gpointer data) {
    (void)w; (void)e; (void)data;
    /* Leave surfaces alive until the supervisor reaps the scenes. */
    puts("closed"); fflush(stdout);
    gtk_widget_hide(w);
    return TRUE;
}
static gboolean key_press(GtkWidget *w, GdkEventKey *event, gpointer data) {
    (void)data;
    if (event->keyval == GDK_KEY_Escape) { close_preview(w, NULL, NULL); return TRUE; }
    return FALSE;
}
static void stop_clicked(GtkButton *button, gpointer window) {
    (void)button; close_preview(GTK_WIDGET(window), NULL, NULL);
}
static gboolean input_ready(GIOChannel *channel, GIOCondition condition, gpointer data) {
    (void)data;
    if (condition & (G_IO_HUP | G_IO_ERR)) { stop_preview(); return G_SOURCE_REMOVE; }
    gchar *line = NULL;
    if (g_io_channel_read_line(channel, &line, NULL, NULL, NULL) == G_IO_STATUS_NORMAL) {
        if (g_strcmp0(line, "live\n") == 0) live_started = g_get_monotonic_time();
        else if (g_strcmp0(line, "applied\n") == 0) gtk_label_set_text(GTK_LABEL(status_label), "PREPARING PRESET");
        g_free(line);
    }
    return G_SOURCE_CONTINUE;
}
static gboolean tick(gpointer data) {
    (void)data;
    if (live_started) {
        int remaining = MAX(0, 60 - (int)((g_get_monotonic_time() - live_started) / G_USEC_PER_SEC));
        gchar *text = g_strdup_printf("LIVE  ·  0:%02d", remaining);
        gtk_label_set_text(GTK_LABEL(status_label), text); g_free(text);
    }
    return G_SOURCE_CONTINUE;
}
static GtkWidget *label(const char *text, const char *name) {
    GtkWidget *widget = gtk_label_new(text);
    gtk_widget_set_name(widget, name);
    gtk_label_set_xalign(GTK_LABEL(widget), 0);
    return widget;
}
static GtkWidget *block(const char *name, int size) {
    GtkWidget *widget = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 0);
    gtk_widget_set_name(widget, name);
    gtk_widget_set_size_request(widget, size, size);
    gtk_widget_set_valign(widget, GTK_ALIGN_CENTER);
    return widget;
}
/* The interface fonts ship beside this executable in the verified payload.
 * They are added to Pango's own fontconfig set; if that fails, system faces
 * are used. The Archivo subset names its variable family "Archivo SemiBold". */
static void register_fonts(void) {
    PangoFontMap *map = pango_cairo_font_map_get_default();
    gchar *exe = g_file_read_link("/proc/self/exe", NULL);
    if (!exe || !PANGO_IS_FC_FONT_MAP(map)) { g_free(exe); return; }
    FcConfig *config = FcInitLoadConfigAndFonts();
    gchar *dir = g_path_get_dirname(exe);
    const char *names[] = { "fonts/archivo-latin-variable.ttf", "fonts/jetbrains-mono-latin-variable.ttf" };
    for (guint i = 0; i < G_N_ELEMENTS(names); i++) {
        gchar *path = g_build_filename(dir, names[i], NULL);
        FcConfigAppFontAddFile(config, (const FcChar8 *)path);
        g_free(path);
    }
    pango_fc_font_map_set_config(PANGO_FC_FONT_MAP(map), config);
    FcConfigDestroy(config);
    g_free(dir); g_free(exe);
}
int main(int argc, char **argv) {
    /* Lifetime is also bound to the supervisor pipe and parent process. */
    pid_t parent = getppid();
    if (prctl(PR_SET_PDEATHSIG, SIGTERM) != 0 || getppid() != parent) return 1;
    g_setenv("GDK_BACKEND", "x11", TRUE);
    if (!gtk_init_check(&argc, &argv) || !GDK_IS_X11_DISPLAY(gdk_display_get_default())) {
        fputs("An accessible X11/XWayland display is required.\n", stderr); return 1;
    }
    register_fonts();
    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(window), "Basalto — Live comparison");
    gtk_window_set_resizable(GTK_WINDOW(window), FALSE);
    gtk_window_set_position(GTK_WINDOW(window), GTK_WIN_POS_CENTER);
    gtk_widget_set_visual(window, gdk_screen_get_system_visual(gtk_widget_get_screen(window)));
    g_signal_connect(window, "delete-event", G_CALLBACK(close_preview), NULL);
    g_signal_connect(window, "key-press-event", G_CALLBACK(key_press), NULL);
    /* Basalt & Ember: warm basalt neutrals, one ember accent, zero radius. */
    GtkCssProvider *css = gtk_css_provider_new();
    gtk_css_provider_load_from_data(css,
        "window { background: #14110f; color: #f4ede4; font-family: 'Archivo SemiBold', Archivo, sans-serif; font-size: 14px; }"
        "#mark, #dot { background: #ff6b2c; }"
        "#wordmark { font-weight: 800; font-stretch: expanded; font-size: 15px; letter-spacing: 2px; }"
        "#title { font-weight: 800; font-stretch: expanded; font-size: 30px; }"
        /* No letter-spacing on labels with spaces: GTK3 then reserves a second line. */
        "#meta, #status, #pane-label { font-family: 'JetBrains Mono', monospace; font-weight: 700; font-size: 11px; }"
        "#meta, #pane-label { color: #b0a190; }"
        "#pane { background: #1c1815; padding: 12px; }"
        "#pane-label { padding-bottom: 10px; }"
        "#foot { color: #b0a190; font-size: 12px; }"
        "button { background: #ff6b2c; background-image: none; color: #1a0d05; border: 0; border-radius: 0;"
        "box-shadow: none; text-shadow: none; padding: 12px 20px; font-weight: 700; }"
        "button label { color: #1a0d05; }"
        "button:hover { background: #ff8a52; }"
        "button:focus { outline: 2px solid #f4ede4; outline-offset: 2px; }", -1, NULL);
    gtk_style_context_add_provider_for_screen(gtk_widget_get_screen(window), GTK_STYLE_PROVIDER(css), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(css);
    GdkMonitor *monitor = gdk_display_get_primary_monitor(gdk_display_get_default());
    if (!monitor) monitor = gdk_display_get_monitor(gdk_display_get_default(), 0);
    GdkRectangle area = {0, 0, 1280, 800};
    if (monitor) gdk_monitor_get_workarea(monitor, &area);
    int width = MIN(560, MIN((area.width - 160) / 2, (area.height - 300) * 4 / 3));
    if (width < 240) { fputs("Display is too small for a split preview. Use captured mode.\n", stderr); return 1; }
    width -= width % 4;
    GtkWidget *layout = gtk_box_new(GTK_ORIENTATION_VERTICAL, 16);
    gtk_container_set_border_width(GTK_CONTAINER(layout), 28);
    gtk_container_add(GTK_CONTAINER(window), layout);

    GtkWidget *header = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 20);
    gtk_box_pack_start(GTK_BOX(layout), header, FALSE, FALSE, 0);
    GtkWidget *headings = gtk_box_new(GTK_ORIENTATION_VERTICAL, 10);
    GtkWidget *brand = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_box_pack_start(GTK_BOX(brand), block("mark", 12), FALSE, FALSE, 0);
    gtk_box_pack_start(GTK_BOX(brand), label("BASALTO", "wordmark"), FALSE, FALSE, 0);
    gtk_box_pack_start(GTK_BOX(headings), brand, FALSE, FALSE, 0);
    gtk_box_pack_start(GTK_BOX(headings), label("Live comparison", "title"), FALSE, FALSE, 0);
    gtk_box_pack_start(GTK_BOX(header), headings, TRUE, TRUE, 0);
    GtkWidget *stop = gtk_button_new_with_label("Stop preview");
    gtk_widget_set_valign(stop, GTK_ALIGN_END);
    gtk_box_pack_end(GTK_BOX(header), stop, FALSE, FALSE, 0);
    g_signal_connect(stop, "clicked", G_CALLBACK(stop_clicked), window);

    /* "Preview: Scene · Preset" from the supervisor is shown as "SCENE · PRESET". */
    const char *subject = argc > 1 ? argv[1] : "Controlled Vulkan scene";
    if (g_str_has_prefix(subject, "Preview: ")) subject += strlen("Preview: ");
    gchar *upper = g_utf8_strup(subject, -1);
    GtkWidget *info = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    gtk_box_pack_start(GTK_BOX(layout), info, FALSE, FALSE, 0);
    GtkWidget *meta = label(upper, "meta");
    gtk_label_set_ellipsize(GTK_LABEL(meta), PANGO_ELLIPSIZE_END);
    gtk_box_pack_start(GTK_BOX(info), meta, TRUE, TRUE, 0);
    g_free(upper);
    status_label = label("PREPARING ORIGINAL", "status");
    gtk_box_pack_end(GTK_BOX(info), status_label, FALSE, FALSE, 0);
    gtk_box_pack_end(GTK_BOX(info), block("dot", 10), FALSE, FALSE, 0);

    GtkWidget *panes = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 2);
    gtk_box_pack_start(GTK_BOX(layout), panes, FALSE, FALSE, 0);
    GtkWidget *surfaces[2];
    for (int i = 0; i < 2; i++) {
        GtkWidget *column = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
        gtk_widget_set_name(column, "pane");
        gtk_box_pack_start(GTK_BOX(panes), column, FALSE, FALSE, 0);
        gtk_box_pack_start(GTK_BOX(column), label(i ? "PRESET APPLIED" : "ORIGINAL", "pane-label"), FALSE, FALSE, 0);
        surfaces[i] = gtk_drawing_area_new();
        gtk_widget_set_size_request(surfaces[i], width, width * 3 / 4);
        gtk_box_pack_start(GTK_BOX(column), surfaces[i], FALSE, FALSE, 0);
    }
    gtk_box_pack_start(GTK_BOX(layout), label("Direct rendering · independent animation · no desktop capture · Esc stops", "foot"), FALSE, FALSE, 0);
    gtk_widget_show_all(window);
    gdk_display_sync(gdk_display_get_default());
    unsigned long ids[2];
    for (int i = 0; i < 2; i++) {
        GdkWindow *surface = gtk_widget_get_window(surfaces[i]);
        if (!gdk_window_ensure_native(surface)) return 1;
        ids[i] = gdk_x11_window_get_xid(surface);
    }
    int scale = gtk_widget_get_scale_factor(surfaces[0]);
    /* Ensure parent creation reached X before another client uses these IDs. */
    gdk_display_sync(gdk_display_get_default());
    printf("{\"original\":%lu,\"applied\":%lu,\"width\":%d,\"height\":%d}\n", ids[0], ids[1], width * scale, width * 3 / 4 * scale);
    fflush(stdout);
    GIOChannel *input = g_io_channel_unix_new(STDIN_FILENO);
    g_io_add_watch(input, G_IO_IN | G_IO_HUP | G_IO_ERR, input_ready, NULL);
    g_timeout_add(250, tick, NULL);
    gtk_main();
    g_io_channel_unref(input);
    return 0;
}
