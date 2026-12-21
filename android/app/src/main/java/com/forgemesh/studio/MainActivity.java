package com.forgemesh.studio;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.util.Base64;
import android.widget.SeekBar;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RadialGradient;
import android.graphics.Shader;
import android.graphics.SweepGradient;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.text.SimpleDateFormat;
import java.util.Arrays;
import java.util.Date;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * ForgeMesh Studio v1.3.0 — 100% Custom-Made Monochrome 3D Modeling & Film Animator Studio UI:
 * - Zero stock Android PopupMenu / AlertDialog / Toast.
 * - True edge-to-edge immersive fullscreen (0dp wasted top padding).
 * - Connected Top Bar with crisp curved U-turn Undo/Redo icons at left-front + file/edit/add/mod/view/explorer/anim/mode tabs.
 * - Custom Monochrome Film Animator Timeline & Dopesheet Scrubber (1..120 frames, 24/30/60 FPS, Play/Pause/Stop,
 *   Prev/Next Keyframe, Auto-Key REC, Object & Camera Keyframes, Onion Skinning, Easing curves, Film Presets).
 * - Real Animated Exports: .glb (glTF 2.0 animations), .fbx (FBX 7.4 AnimationCurve), .usda (USD timeSamples), .obj, .stl, .png.
 */
public class MainActivity extends Activity {
    private static final int REQ_OPEN_OBJ = 101;
    private static final int REQ_OPEN_TEX = 102;
    private static final int REQ_ASSET_MODEL = 103;
    private static final int REQ_ASSET_TEX = 104;
    private static final int REQ_VFX_TEX = 105;
    private static final int REQ_VFX_FLIPBOOK = 106;
    private long pendingTexObjId = -1;
    private int activeTextureTab = 0;
    private final java.util.HashMap<Long, File> lastTextureFiles = new java.util.HashMap<>();
    private int assetManagerTab = 0; // 0=Textures, 1=Models, 2=Materials, 3=Projects
    private String assetSearchQuery = "";
    private ForgeWgpuView glView;
    private FrameLayout rootLayout;
    private View editorChrome;
    private LinearLayout mainMenuOverlay;
    private LinearLayout projectGridContainer;
    private View resumeBtn;
    private TextView projectsCountLabel;
    private String projectSearchQuery = "";
    private boolean projectGridMode = false;
    private String selectedProjectFile = "";
    private TextView modeTabLabel;
    private ImageView modeTabIcon;
    private TextView explorerTabLabel;
    private ImageView explorerTabIcon;
    private TextView animTabLabel;
    private ImageView animTabIcon;
    private TextView statsBadge;
    private TextView studioToastPill;
    private LinearLayout bottomDockRow;
    private LinearLayout explorerDrawer;
    private LinearLayout explorerTreeContainer;
    private LinearLayout inspectorContainer;
    private FrameLayout timelinePanel;
    private boolean vfxNodeSelected = false;
    private final java.util.HashSet<Long> collapsedGroups = new java.util.HashSet<>();
    private int vfxStudioTab = 0;
    private int vfxNumSeqChannel = 0;
    private LinearLayout uvPanel;
    private LinearLayout knifeHudPill;
    private TextView kfBtnNew, kfBtnMid, kfBtnThru, kfBtnX, kfBtnY, kfBtnZ, kfBtnAngle, kfBtnCancel;
    private UvEditorView uvEditorView;
    private String lastDockJson = "";
    private LinearLayout animWindowBody;
    private View animCornerGrip;
    private View animPaneTimeline;
    private View animPaneGraph;
    private GraphEditorView graphEditorView;
    private View animPanePresets;
    private View animPaneExport;
    private LinearLayout animSubTabTimeline;
    private LinearLayout animSubTabGraph;
    private LinearLayout animSubTabPresets;
    private LinearLayout animSubTabExport;
    private ImageView animCollapseBtn;
    private TimelineScrubberView timelineScrubber;
    private ImageView tlPlayIcon;
    private TextView tlPlayLbl;
    private TextView tlFrameBadge;
    private ImageView tlRecIcon;
    private TextView tlRecLbl;
    private ImageView tlCamTrackIcon;
    private TextView tlCamTrackLbl;
    private ImageView tlOnionIcon;
    private TextView tlOnionLbl;
    private TextView tlEaseLbl;
    private TextView tlFpsLbl;
    private ImageView presetRecIcon;
    private TextView presetRecLbl;
    private ImageView presetCamTrackIcon;
    private TextView presetCamTrackLbl;
    private ImageView presetOnionIcon;
    private TextView presetOnionLbl;
    private TextView presetEaseLbl;
    private TextView presetFpsLbl;
    private int animActiveSubTab = 0;
    private boolean animWinCollapsed = false;
    private boolean animWinInitialized = false;
    private int animWinX = 0;
    private int animWinY = 0;
    private int animWinW = 0;
    private int animWinH = 0;
    private FrameLayout popoverOverlay;
    private FrameLayout modalOverlay;
    private final Handler uiHandler = new Handler(Looper.getMainLooper());
    private Runnable hideToastTask;
    private boolean explorerOpen = false;
    private boolean multiSelectMode = false;
    private ImageView multiSelBtn;
    private TextView explorerTitleTv;
    private boolean timelineOpen = false;
    private boolean animPlaying = false;
    private boolean wireOverlayOn = false;
    private ImageView wireTopBtn;
    private boolean materialYouEnabled = false;
    private boolean showStatsHud = true;
    private boolean autoFitImports = true;
    private boolean autoSaveProjects = true;
    private float orbitSensitivity = 1.0f;
    private boolean invertOrbitY = false;
    private int defaultShadingIdx = 0; // 0=Solid, 1=MatCap, 2=Wireframe, 3=X-Ray
    private ImageView settingsTopBtn;
    private McpBridgeService mcpBridge;
    private boolean mcpRemoteEnabled = false;
    private boolean mcpLocalEnabled = false;
    private String mcpWorkerUrl = McpBridgeService.DEFAULT_WORKER_BASE;
    private String mcpToken = "";
    private String mcpStatusText = "OFFLINE";
    private boolean mcpLiveWatch = true;
    private int mcpLiveStepMs = 220;
    private TextView aiLivePill;
    private Runnable hideAiLivePillTask;
    private LinearLayout topBarWrapperRef;
    private LinearLayout topMenuBarRef;
    private LinearLayout modeRibbonBarRef;
    private LinearLayout modeRibbonRow;
    private TextView topProjectTitleLabel;
    private View topBottomBorderRef;
    private FrameLayout bottomDockRef;
    private LinearLayout animTitleBarRef;
    private String activeMode = "mode_object";
    private String activeProjectName = "Scene_1";
    private boolean hasActiveSession = false;

    private final Runnable playbackUiTicker = new Runnable() {
        @Override
        public void run() {
            if (animPlaying) {
                refreshTimelineUi();
        String curDockJson = NativeBridge.getDockToolsJson();
        if (curDockJson != null && !curDockJson.equals(lastDockJson)) {
            rebuildBottomDock();
        }
        if (uvEditorView != null && uvPanel != null && uvPanel.getVisibility() == View.VISIBLE) {
            uvEditorView.refreshUvData();
        }
                uiHandler.postDelayed(this, 33);
            }
        }
    };

    private static final class MenuEntry {
        final String iconKey;
        final String label;
        final String badge;
        final Runnable action;
        MenuEntry(String iconKey, String label, String badge, Runnable action) {
            this.iconKey = iconKey;
            this.label = label;
            this.badge = badge;
            this.action = action;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        SharedPreferences prefs = getSharedPreferences("forgemesh_prefs", MODE_PRIVATE);
        materialYouEnabled = prefs.getBoolean("material_you_enabled", false);
        showStatsHud = prefs.getBoolean("show_stats_hud", true);
        autoFitImports = prefs.getBoolean("auto_fit_imports", true);
        autoSaveProjects = prefs.getBoolean("auto_save_projects", true);
        orbitSensitivity = prefs.getFloat("orbit_sensitivity", 1.0f);
        invertOrbitY = prefs.getBoolean("invert_orbit_y", false);
        defaultShadingIdx = prefs.getInt("default_shading_idx", 0);
        mcpRemoteEnabled = prefs.getBoolean("mcp_remote_enabled", false);
        mcpLocalEnabled = prefs.getBoolean("mcp_local_enabled", false);
        mcpLiveWatch = prefs.getBoolean("mcp_live_watch", true);
        mcpLiveStepMs = prefs.getInt("mcp_live_step_ms", 220);
        mcpWorkerUrl = McpBridgeService.DEFAULT_WORKER_BASE;
        mcpToken = prefs.getString("mcp_token", "");
        if (mcpToken == null || mcpToken.trim().length() < 12) {
            mcpToken = McpBridgeService.generateToken();
            prefs.edit().putString("mcp_token", mcpToken).apply();
        }
        applyImmersiveFullscreen();
        NativeBridge.initEngine();
        String[] initShades = {"shade_mode_solid", "shade_mode_matcap", "shade_mode_wire", "shade_mode_xray"};
        if (defaultShadingIdx >= 0 && defaultShadingIdx < initShades.length) {
            NativeBridge.dispatchAction(initShades[defaultShadingIdx]);
        }

        rootLayout = new FrameLayout(this);
        rootLayout.setBackgroundColor(Color.parseColor("#1E1E1E"));

        glView = new ForgeWgpuView(this);
        glView.setOnSceneChangedListener(this::refreshSceneUi);
        glView.setOrbitSensitivity(orbitSensitivity);
        glView.setInvertOrbitY(invertOrbitY);
        mcpBridge = new McpBridgeService(new McpBridgeService.HostCallback() {
            @Override
            public void onSceneMutated(String toastMsg) {
                hasActiveSession = true;
                if (glView != null) glView.reloadMesh();
                refreshSceneUi();
                if (toastMsg != null && !toastMsg.isEmpty()) showStudioToast(toastMsg);
            }
            @Override
            public void onTunnelStateChanged(String statusLabel, boolean remoteConnected, boolean localRunning) {
                mcpStatusText = statusLabel;
            }
            @Override
            public boolean getAutoFitImports() {
                return autoFitImports;
            }
            @Override
            public void onAiStepStatus(String stepLabel) {
                uiHandler.post(() -> updateAiLivePill(stepLabel));
            }
        });
        mcpBridge.setLiveWatch(mcpLiveWatch, mcpLiveStepMs);
        NativeBridge.execJson("{\"cmd\":\"set_ai_watch\",\"enabled\":" + mcpLiveWatch + "}");
        mcpBridge.configure(mcpWorkerUrl, mcpToken, mcpRemoteEnabled, mcpLocalEnabled);
        rootLayout.addView(glView, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Editor Chrome
        FrameLayout chrome = new FrameLayout(this);
        editorChrome = chrome;

        // 1. Two-Row Studio Top Bar (Row 1: Desktop Menu Bar; Row 2: Ribbon-Style Mode Bar; tools stay in bottom dock)
        LinearLayout topBarWrapper = new LinearLayout(this);
        topBarWrapperRef = topBarWrapper;
        topBarWrapper.setOrientation(LinearLayout.VERTICAL);
        topBarWrapper.setBackgroundColor(Color.parseColor("#F514161D"));

        // --- Row 1: Upper Desktop Menu Bar (File, Edit, Add, View, Modifiers, Lighting, Assets, Settings + Project Title) ---
        LinearLayout topMenuBar = new LinearLayout(this);
        topMenuBarRef = topMenuBar;
        topMenuBar.setOrientation(LinearLayout.HORIZONTAL);
        topMenuBar.setGravity(Gravity.CENTER_VERTICAL);
        topMenuBar.setBackgroundColor(Color.parseColor("#FA12141A"));
        topMenuBar.setMinimumHeight(dp(28));

        HorizontalScrollView menuScroll = new HorizontalScrollView(this);
        menuScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout menuRow = new LinearLayout(this);
        menuRow.setOrientation(LinearLayout.HORIZONTAL);
        menuRow.setGravity(Gravity.CENTER_VERTICAL);
        menuRow.setPadding(dp(8), 0, dp(8), 0);

        ImageView brandIcon = new ImageView(this);
        brandIcon.setImageDrawable(new OutlineIconDrawable(this, "add_cube", Color.WHITE));
        LinearLayout.LayoutParams bLp = new LinearLayout.LayoutParams(dp(15), dp(15));
        bLp.rightMargin = dp(8);
        menuRow.addView(brandIcon, bLp);

        View brandDiv = new View(this);
        brandDiv.setBackgroundColor(Color.parseColor("#2A2E3A"));
        LinearLayout.LayoutParams bdLp = new LinearLayout.LayoutParams(dp(1), dp(14));
        bdLp.rightMargin = dp(4);
        menuRow.addView(brandDiv, bdLp);

        menuRow.addView(makeDesktopMenuItem("File", this::showFileMenu));
        menuRow.addView(makeDesktopMenuItem("Edit", this::showEditMenu));
        menuRow.addView(makeDesktopMenuItem("Add", this::showAddMenu));
        menuRow.addView(makeDesktopMenuItem("View", this::showViewMenu));
        menuRow.addView(makeDesktopMenuItem("Modifiers", this::showModifiersMenu));
        menuRow.addView(makeDesktopMenuItem("Lighting", this::showLightingRenderPanel));
        menuRow.addView(makeDesktopMenuItem("Assets", v -> showAssetManagerModal(assetManagerTab)));
        menuRow.addView(makeDesktopMenuItem("Settings", v -> showSettingsModal()));

        menuScroll.addView(menuRow);
        topMenuBar.addView(menuScroll, new LinearLayout.LayoutParams(
            0, ViewGroup.LayoutParams.MATCH_PARENT, 1f));

        topProjectTitleLabel = new TextView(this);
        topProjectTitleLabel.setText(activeProjectName + " - ForgeMesh");
        topProjectTitleLabel.setTextSize(11f);
        topProjectTitleLabel.setTextColor(Color.parseColor("#C8CDD8"));
        topProjectTitleLabel.setSingleLine(true);
        topProjectTitleLabel.setEllipsize(android.text.TextUtils.TruncateAt.END);
        topProjectTitleLabel.setMaxWidth(dp(180));
        topProjectTitleLabel.setPadding(dp(8), 0, dp(12), 0);
        topMenuBar.addView(topProjectTitleLabel, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        topBarWrapper.addView(topMenuBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(28)));

        View row1Sep = new View(this);
        row1Sep.setBackgroundColor(Color.parseColor("#252834"));
        topBarWrapper.addView(row1Sep, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        // --- Row 2: Ribbon-Style Mode Bar (Icon-over-Label tiles with blue active pill + group dividers) ---
        LinearLayout modeRibbonBar = new LinearLayout(this);
        modeRibbonBarRef = modeRibbonBar;
        modeRibbonBar.setOrientation(LinearLayout.HORIZONTAL);
        modeRibbonBar.setGravity(Gravity.CENTER_VERTICAL);
        modeRibbonBar.setBackgroundColor(Color.parseColor("#F51A1C24"));
        modeRibbonBar.setMinimumHeight(dp(48));

        HorizontalScrollView modeRibbonScroll = new HorizontalScrollView(this);
        modeRibbonScroll.setHorizontalScrollBarEnabled(false);
        modeRibbonRow = new LinearLayout(this);
        modeRibbonRow.setOrientation(LinearLayout.HORIZONTAL);
        modeRibbonRow.setGravity(Gravity.CENTER_VERTICAL);
        modeRibbonRow.setPadding(dp(6), dp(3), dp(6), dp(3));
        modeRibbonScroll.addView(modeRibbonRow);
        modeRibbonBar.addView(modeRibbonScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        rebuildModeRibbon();

        topBarWrapper.addView(modeRibbonBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(48)));

        View topBottomBorder = new View(this);
        topBottomBorderRef = topBottomBorder;
        topBottomBorder.setBackgroundColor(Color.parseColor("#2D3140"));
        topBarWrapper.addView(topBottomBorder, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        chrome.addView(topBarWrapper, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP));

        // 2. Micro stats readout
        statsBadge = new TextView(this);
        statsBadge.setTextSize(10.5f);
        statsBadge.setTypeface(Typeface.MONOSPACE);
        statsBadge.setTextColor(Color.parseColor("#B8BCC4"));
        statsBadge.setPadding(dp(8), dp(4), dp(8), dp(4));
        GradientDrawable badgeBg = new GradientDrawable();
        badgeBg.setColor(Color.parseColor("#99181818"));
        badgeBg.setStroke(dp(1), Color.parseColor("#3A3A3A"));
        badgeBg.setCornerRadius(dp(6));
        statsBadge.setBackground(badgeBg);
        FrameLayout.LayoutParams sLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.START);
        sLp.setMargins(dp(10), dp(84), 0, 0);
        statsBadge.setVisibility(showStatsHud ? View.VISIBLE : View.GONE);
        chrome.addView(statsBadge, sLp);

        // 2b. Live AI Step-by-Step HUD Pill (top-center, monochrome + cyan indicator)
        aiLivePill = new TextView(this);
        aiLivePill.setTextSize(11.0f);
        aiLivePill.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        aiLivePill.setTextColor(Color.parseColor("#E6F7F8"));
        aiLivePill.setPadding(dp(12), dp(5), dp(12), dp(5));
        GradientDrawable aiPillBg = new GradientDrawable();
        aiPillBg.setColor(Color.parseColor("#E6161C20"));
        aiPillBg.setStroke(dp(1), Color.parseColor("#5CE1E6"));
        aiPillBg.setCornerRadius(dp(14));
        aiLivePill.setBackground(aiPillBg);
        aiLivePill.setVisibility(View.GONE);
        FrameLayout.LayoutParams aiLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        aiLp.setMargins(dp(10), dp(84), dp(10), 0);
        chrome.addView(aiLivePill, aiLp);

        // 3. Custom Floating Studio Toast Pill
        studioToastPill = new TextView(this);
        studioToastPill.setTextSize(11.5f);
        studioToastPill.setTypeface(Typeface.MONOSPACE);
        studioToastPill.setTextColor(Color.WHITE);
        studioToastPill.setPadding(dp(14), dp(6), dp(14), dp(6));
        GradientDrawable toastBg = new GradientDrawable();
        toastBg.setColor(Color.parseColor("#EE222222"));
        toastBg.setStroke(dp(1), Color.parseColor("#7A7A7A"));
        toastBg.setCornerRadius(dp(16));
        studioToastPill.setBackground(toastBg);
        studioToastPill.setVisibility(View.GONE);
        FrameLayout.LayoutParams tLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        tLp.setMargins(0, dp(84), 0, 0);
        chrome.addView(studioToastPill, tLp);

        // 4. Collapsible Explorer & Properties Inspector Drawer (Right side)
        explorerDrawer = buildExplorerDrawer();
        explorerDrawer.setVisibility(View.GONE);
        FrameLayout.LayoutParams exLp = new FrameLayout.LayoutParams(
            dp(242), ViewGroup.LayoutParams.MATCH_PARENT, Gravity.END);
        exLp.setMargins(0, dp(80), dp(6), dp(74));
        chrome.addView(explorerDrawer, exLp);

        // 5. Floating Pill Bottom Dock
        LinearLayout bottomStack = new LinearLayout(this);
        bottomStack.setOrientation(LinearLayout.VERTICAL);
        bottomStack.setGravity(Gravity.CENTER_HORIZONTAL);

        FrameLayout bottomDock = new FrameLayout(this);
        bottomDockRef = bottomDock;
        GradientDrawable dockBg = new GradientDrawable();
        dockBg.setColor(Color.parseColor("#EC2B2B2B"));
        dockBg.setCornerRadius(dp(18));
        dockBg.setStroke(dp(1), Color.parseColor("#747474"));
        bottomDock.setBackground(dockBg);
        bottomDock.setPadding(dp(8), dp(5), dp(8), dp(5));

        HorizontalScrollView botScroll = new HorizontalScrollView(this);
        botScroll.setHorizontalScrollBarEnabled(false);
        bottomDockRow = new LinearLayout(this);
        bottomDockRow.setOrientation(LinearLayout.HORIZONTAL);
        bottomDockRow.setGravity(Gravity.CENTER_VERTICAL);
        botScroll.addView(bottomDockRow);
        bottomDock.addView(botScroll);

        LinearLayout.LayoutParams dockLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        dockLp.setMargins(dp(12), 0, dp(12), dp(10));
        bottomStack.addView(bottomDock, dockLp);

        chrome.addView(bottomStack, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL));

        // 5b. Desktop-Style Movable & Resizable Film Animator Window (floats freely over viewport)
        timelinePanel = buildFilmTimelinePanel();
        timelinePanel.setVisibility(View.GONE);
        chrome.addView(timelinePanel, new FrameLayout.LayoutParams(dp(380), dp(176), Gravity.TOP | Gravity.START));

        chrome.setVisibility(View.GONE);
        rootLayout.addView(chrome, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 5a. Floating Compact Blender Knife HUD Pill (only visible while Knife tool is active)
        knifeHudPill = buildKnifeHudPill();
        knifeHudPill.setVisibility(View.GONE);
        FrameLayout.LayoutParams kfLp = new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        kfLp.gravity = Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL;
        kfLp.setMargins(0, 0, 0, dp(74));
        rootLayout.addView(knifeHudPill, kfLp);

        // 5b. Floating 2D UV Canvas Editor Panel (auto-opens in UV / Retopo mode)
        uvPanel = buildUvCanvasPanel();
        uvPanel.setVisibility(View.GONE);
        FrameLayout.LayoutParams uvLp = new FrameLayout.LayoutParams(dp(236), dp(264));
        uvLp.gravity = Gravity.BOTTOM | Gravity.START;
        uvLp.setMargins(dp(12), 0, 0, dp(76));
        rootLayout.addView(uvPanel, uvLp);

        // 6. Exact 2-Column Split Main Menu
        mainMenuOverlay = buildSplitMainMenu();
        rootLayout.addView(mainMenuOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 7. Custom Popover Menu Overlay
        popoverOverlay = new FrameLayout(this);
        popoverOverlay.setVisibility(View.GONE);
        popoverOverlay.setBackgroundColor(Color.parseColor("#33000000"));
        popoverOverlay.setOnClickListener(v -> dismissPopovers());
        rootLayout.addView(popoverOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 8. Custom Monochrome Modal Dialog Overlay
        modalOverlay = new FrameLayout(this);
        modalOverlay.setVisibility(View.GONE);
        modalOverlay.setBackgroundColor(Color.parseColor("#99000000"));
        modalOverlay.setOnClickListener(v -> dismissModal());
        rootLayout.addView(modalOverlay, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        applyThemeLive();
        rebuildBottomDock();
        refreshSceneUi();
        refreshProjectList();
        setContentView(rootLayout);
    }

    // ==================== OPTIONAL MATERIAL YOU (DYNAMIC COLOR) THEME ====================

    private int withAlpha(int color, int alpha) {
        return Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color));
    }

    private int sysColor(int resId, int fallback) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            try { return getColor(resId); } catch (Exception ignored) {}
        }
        return fallback;
    }

    private int cSurface(int alpha) {
        if (!materialYouEnabled) return withAlpha(Color.parseColor("#2C2C2C"), alpha);
        int base = sysColor(android.R.color.system_neutral1_900, Color.parseColor("#1D1B22"));
        return withAlpha(base, alpha);
    }

    private int cPanelBg(int alpha) {
        if (!materialYouEnabled) return withAlpha(Color.parseColor("#202020"), alpha);
        int base = sysColor(android.R.color.system_neutral2_900, Color.parseColor("#221F2A"));
        return withAlpha(base, alpha);
    }

    private int cChipBg() {
        if (!materialYouEnabled) return Color.parseColor("#2E3034");
        return sysColor(android.R.color.system_neutral2_800, Color.parseColor("#312D3C"));
    }

    private int cBorder() {
        if (!materialYouEnabled) return Color.parseColor("#666666");
        return sysColor(android.R.color.system_neutral2_600, Color.parseColor("#6E6780"));
    }

    private int cAccent() {
        if (!materialYouEnabled) return Color.parseColor("#FF9A3C");
        return sysColor(android.R.color.system_accent1_200, Color.parseColor("#B8C4FF"));
    }

    private int cPillActiveBg() {
        if (!materialYouEnabled) return Color.parseColor("#F2F2F2");
        return sysColor(android.R.color.system_accent1_200, Color.parseColor("#C2CCFF"));
    }

    private int cPillActiveFg() {
        if (!materialYouEnabled) return Color.parseColor("#161616");
        return sysColor(android.R.color.system_accent1_900, Color.parseColor("#141930"));
    }

    private void toggleMaterialYouTheme() {
        materialYouEnabled = !materialYouEnabled;
        getSharedPreferences("forgemesh_prefs", MODE_PRIVATE)
            .edit()
            .putBoolean("material_you_enabled", materialYouEnabled)
            .apply();
        applyThemeLive();
        rebuildBottomDock();
        refreshSceneUi();
        String label = materialYouEnabled
            ? (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ? "Theme: Material You (Dynamic)" : "Theme: Dynamic Accent")
            : "Theme: Studio Monochrome";
        showStudioToast(label);
    }

    private void applyThemeLive() {
        if (topBarWrapperRef != null) {
            topBarWrapperRef.setBackgroundColor(materialYouEnabled ? cSurface(0xF5) : Color.parseColor("#F514161D"));
        }
        if (topMenuBarRef != null) {
            topMenuBarRef.setBackgroundColor(materialYouEnabled ? cPanelBg(0xFA) : Color.parseColor("#FA12141A"));
        }
        if (modeRibbonBarRef != null) {
            modeRibbonBarRef.setBackgroundColor(materialYouEnabled ? cSurface(0xF5) : Color.parseColor("#F51A1C24"));
        }
        rebuildModeRibbon();
        if (topBottomBorderRef != null) {
            topBottomBorderRef.setBackgroundColor(cBorder());
        }
        if (bottomDockRef != null) {
            GradientDrawable dockBg = new GradientDrawable();
            dockBg.setColor(cSurface(0xEC));
            dockBg.setCornerRadius(dp(18));
            dockBg.setStroke(dp(1), cBorder());
            bottomDockRef.setBackground(dockBg);
        }
        if (explorerDrawer != null) {
            GradientDrawable exBg = new GradientDrawable();
            exBg.setColor(cPanelBg(0xEE));
            exBg.setStroke(dp(1), cBorder());
            exBg.setCornerRadius(dp(12));
            explorerDrawer.setBackground(exBg);
        }
        if (knifeHudPill != null) {
            GradientDrawable kBg = new GradientDrawable();
            kBg.setColor(cSurface(0xEE));
            kBg.setCornerRadius(dp(16));
            kBg.setStroke(dp(1), cBorder());
            knifeHudPill.setBackground(kBg);
        }
        if (uvPanel != null) {
            GradientDrawable uvBg = new GradientDrawable();
            uvBg.setColor(cPanelBg(0xF2));
            uvBg.setCornerRadius(dp(12));
            uvBg.setStroke(dp(1), cBorder());
            uvPanel.setBackground(uvBg);
        }
        if (uvEditorView != null) {
            uvEditorView.setAccentColor(cAccent());
        }
        if (graphEditorView != null) {
            graphEditorView.setAccentColor(cAccent());
        }
        if (timelinePanel != null) {
            GradientDrawable tlBg = new GradientDrawable();
            tlBg.setColor(cPanelBg(0xF2));
            tlBg.setCornerRadius(dp(11));
            tlBg.setStroke(dp(1), cBorder());
            timelinePanel.setBackground(tlBg);
        }
        if (animTitleBarRef != null) {
            animTitleBarRef.setBackgroundColor(cChipBg());
        }
        if (statsBadge != null) {
            GradientDrawable bBg = new GradientDrawable();
            bBg.setColor(cPanelBg(0xA8));
            bBg.setStroke(dp(1), cBorder());
            bBg.setCornerRadius(dp(6));
            statsBadge.setBackground(bBg);
        }
        if (studioToastPill != null) {
            GradientDrawable tBg = new GradientDrawable();
            tBg.setColor(cPanelBg(0xEE));
            tBg.setStroke(dp(1), cAccent());
            tBg.setCornerRadius(dp(16));
            studioToastPill.setBackground(tBg);
        }
        setTopTabHighlight(explorerTabIcon, explorerTabLabel, "explorer", explorerOpen);
        setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", timelineOpen);
    }

    private void applyImmersiveFullscreen() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(lp);
        }
        View decor = getWindow().getDecorView();
        decor.setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN
        );
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) applyImmersiveFullscreen();
    }

    // ==================== DESKTOP-STYLE MOVABLE & RESIZABLE ANIMATOR WINDOW ====================

    private FrameLayout buildFilmTimelinePanel() {
        FrameLayout win = new FrameLayout(this);
        win.setClickable(true);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#F21E1E1E"));
        bg.setCornerRadius(dp(11));
        bg.setStroke(dp(1), Color.parseColor("#727272"));
        win.setBackground(bg);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
            win.setElevation(dp(8));
        }

        LinearLayout inner = new LinearLayout(this);
        inner.setOrientation(LinearLayout.VERTICAL);

        // 1. Top Edge Vertical Resize Grip
        FrameLayout topResizeZone = new FrameLayout(this);
        View topPill = new View(this);
        GradientDrawable pillBg = new GradientDrawable();
        pillBg.setColor(Color.parseColor("#5C6068"));
        pillBg.setCornerRadius(dp(2));
        topPill.setBackground(pillBg);
        topResizeZone.addView(topPill, new FrameLayout.LayoutParams(dp(36), dp(3), Gravity.CENTER));
        attachTopResizeTouch(topResizeZone);
        inner.addView(topResizeZone, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(10)));

        // 2. Desktop Title Bar (Grip Icon + Icon/Micro-Label Desktop Tabs + Icon Window Controls)
        LinearLayout titleBar = new LinearLayout(this);
        animTitleBarRef = titleBar;
        titleBar.setOrientation(LinearLayout.HORIZONTAL);
        titleBar.setGravity(Gravity.CENTER_VERTICAL);
        titleBar.setBackgroundColor(Color.parseColor("#2A2B2E"));
        titleBar.setPadding(dp(6), dp(2), dp(6), dp(2));

        ImageView dragGrip = new ImageView(this);
        dragGrip.setPadding(dp(3), dp(5), dp(5), dp(5));
        dragGrip.setImageDrawable(new OutlineIconDrawable(this, "grip", Color.parseColor("#9AA0AA")));
        attachWindowDragTouch(dragGrip);
        titleBar.addView(dragGrip, new LinearLayout.LayoutParams(dp(22), dp(26)));

        HorizontalScrollView tabScroll = new HorizontalScrollView(this);
        tabScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout tabStrip = new LinearLayout(this);
        tabStrip.setOrientation(LinearLayout.HORIZONTAL);
        tabStrip.setGravity(Gravity.CENTER_VERTICAL);

        animSubTabTimeline = makeDesktopSubTab("timeline", "Time", 0);
        animSubTabGraph = makeDesktopSubTab("graph", "Graph", 1);
        animSubTabPresets = makeDesktopSubTab("presets", "Presets", 2);
        animSubTabExport = makeDesktopSubTab("export_glb", "Export", 3);
        tabStrip.addView(animSubTabTimeline);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabGraph);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabPresets);
        tabStrip.addView(makeSpacer(dp(3)));
        tabStrip.addView(animSubTabExport);
        tabScroll.addView(tabStrip);
        titleBar.addView(tabScroll, new LinearLayout.LayoutParams(
            0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        attachWindowDragTouch(titleBar);

        titleBar.addView(makeWinIconCtrl("dock", v -> dockAnimatorWindow(false)));
        titleBar.addView(makeSpacer(dp(2)));
        animCollapseBtn = makeWinIconCtrl("collapse", v -> toggleAnimatorCollapsed());
        titleBar.addView(animCollapseBtn);
        titleBar.addView(makeSpacer(dp(2)));
        titleBar.addView(makeWinIconCtrl("close", v -> closeAnimatorWindow()));

        inner.addView(titleBar, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(30)));

        View titleDivider = new View(this);
        titleDivider.setBackgroundColor(Color.parseColor("#4A4C52"));
        inner.addView(titleDivider, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        // 3. Window Body (3 Desktop Tab Panes)
        animWindowBody = new LinearLayout(this);
        animWindowBody.setOrientation(LinearLayout.VERTICAL);
        animWindowBody.setPadding(dp(8), dp(6), dp(8), dp(8));

        animPaneTimeline = buildAnimatorTimelinePane();
        animPaneGraph = buildAnimatorGraphPane();
        animPanePresets = buildAnimatorPresetsPane();
        animPaneExport = buildAnimatorExportPane();

        animWindowBody.addView(animPaneTimeline, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPaneGraph, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPanePresets, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));
        animWindowBody.addView(animPaneExport, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        inner.addView(animWindowBody, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        win.addView(inner, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // 4. Bottom-Right 2D Corner Resize Grip
        animCornerGrip = new View(this) {
            private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
            {
                p.setColor(Color.parseColor("#8C929C"));
                p.setStrokeWidth(1.5f * getResources().getDisplayMetrics().density);
                p.setStrokeCap(Paint.Cap.ROUND);
            }
            @Override
            protected void onDraw(Canvas c) {
                float w = getWidth();
                float h = getHeight();
                float pad = 5f * getResources().getDisplayMetrics().density;
                for (int i = 0; i < 3; i++) {
                    float off = (4f + i * 4.2f) * getResources().getDisplayMetrics().density;
                    c.drawLine(w - pad - off, h - pad, w - pad, h - pad - off, p);
                }
            }
        };
        attachCornerResizeTouch(animCornerGrip);
        win.addView(animCornerGrip, new FrameLayout.LayoutParams(
            dp(26), dp(26), Gravity.BOTTOM | Gravity.END));

        selectAnimatorSubTab(0);
        return win;
    }

    private LinearLayout buildAnimatorTimelinePane() {
        LinearLayout pane = new LinearLayout(this);
        pane.setOrientation(LinearLayout.VERTICAL);

        // Row 1: Pure Icon-First Transport + Keyframe/Camera/Onion/Curve/FPS Strip (micro-labels)
        HorizontalScrollView rowScroll = new HorizontalScrollView(this);
        rowScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);

        row.addView(makeIconMicroBtn("anim_key_prev", "Prev", () -> dispatchAndNotify("anim_key_prev"), null, null));
        row.addView(makeIconMicroBtn("anim_play", "Play", () -> dispatchAndNotify("anim_play"),
            iv -> tlPlayIcon = iv, tv -> tlPlayLbl = tv));
        row.addView(makeIconMicroBtn("anim_stop", "Stop", () -> dispatchAndNotify("anim_stop"), null, null));
        row.addView(makeIconMicroBtn("anim_key_next", "Next", () -> dispatchAndNotify("anim_key_next"), null, null));
        row.addView(makeSpacer(dp(4)));

        tlFrameBadge = new TextView(this);
        tlFrameBadge.setText("001/120");
        tlFrameBadge.setTextSize(9.5f);
        tlFrameBadge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tlFrameBadge.setTextColor(Color.WHITE);
        tlFrameBadge.setPadding(dp(7), dp(5), dp(7), dp(5));
        GradientDrawable fbg = new GradientDrawable();
        fbg.setColor(Color.parseColor("#141414"));
        fbg.setCornerRadius(dp(6));
        fbg.setStroke(dp(1), Color.parseColor("#4A4A4A"));
        tlFrameBadge.setBackground(fbg);
        row.addView(tlFrameBadge);
        row.addView(makeSpacer(dp(4)));

        row.addView(makeIconMicroBtn("anim_auto_key", "Rec", () -> dispatchAndNotify("anim_auto_key"),
            iv -> tlRecIcon = iv, tv -> tlRecLbl = tv));
        row.addView(makeIconMicroBtn("anim_key_insert", "+Key", () -> dispatchAndNotify("anim_key_insert"), null, null));
        row.addView(makeIconMicroBtn("anim_key_delete", "-Key", () -> dispatchAndNotify("anim_key_delete"), null, null));
        row.addView(makeIconMicroBtn("anim_cam_key", "Cam", () -> dispatchAndNotify("anim_cam_key"), null, null));
        row.addView(makeIconMicroBtn("anim_cam_track", "Track", () -> dispatchAndNotify("anim_cam_track"),
            iv -> tlCamTrackIcon = iv, tv -> tlCamTrackLbl = tv));
        row.addView(makeIconMicroBtn("anim_onion", "Onion", () -> dispatchAndNotify("anim_onion"),
            iv -> tlOnionIcon = iv, tv -> tlOnionLbl = tv));
        row.addView(makeIconMicroBtn("anim_cycle_ease", "Bezier", () -> dispatchAndNotify("anim_cycle_ease"),
            null, tv -> tlEaseLbl = tv));
        row.addView(makeIconMicroBtn("fps", "24", () -> dispatchAndNotify("anim_cycle_fps"),
            null, tv -> tlFpsLbl = tv));

        rowScroll.addView(row);
        pane.addView(rowScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Row 2: Resizable Desktop Dopesheet Scrubber
        timelineScrubber = new TimelineScrubberView(this);
        timelineScrubber.setOnScrubListener(frame -> {
            NativeBridge.setFrame((float) frame);
            glView.reloadMesh();
            refreshTimelineUi();
        });
        LinearLayout.LayoutParams sLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        sLp.topMargin = dp(5);
        pane.addView(timelineScrubber, sLp);

        return pane;
    }

    private View buildAnimatorGraphPane() {
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);

        // Top toolbar: [Curve | Values]  [< F1->F30 >] / [Pos|Rot|Scl]  [+Key] [-Key]
        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.HORIZONTAL);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding(dp(2), 0, dp(2), dp(4));

        TextView btnCurve = makeMiniChip("Curve", null);
        TextView btnValues = makeMiniChip("Values", null);

        LinearLayout segBox = new LinearLayout(this);
        segBox.setOrientation(LinearLayout.HORIZONTAL);
        segBox.setGravity(Gravity.CENTER_VERTICAL);
        TextView segPrev = makeMiniChip("<", v -> {
            if (graphEditorView != null) graphEditorView.stepSegment(-1);
        });
        TextView segLbl = new TextView(this);
        segLbl.setText("No Keys");
        segLbl.setTextSize(10f);
        segLbl.setTextColor(0xFFD0D6E0);
        segLbl.setPadding(dp(5), 0, dp(5), 0);
        TextView segNext = makeMiniChip(">", v -> {
            if (graphEditorView != null) graphEditorView.stepSegment(1);
        });
        segBox.addView(segPrev);
        segBox.addView(segLbl);
        segBox.addView(segNext);

        LinearLayout chBox = new LinearLayout(this);
        chBox.setOrientation(LinearLayout.HORIZONTAL);
        chBox.setGravity(Gravity.CENTER_VERTICAL);
        chBox.setVisibility(View.GONE);
        TextView chPos = makeMiniChip("Pos", null);
        TextView chRot = makeMiniChip("Rot", null);
        TextView chScl = makeMiniChip("Scl", null);
        Runnable refreshChStyle = () -> {
            int ch = graphEditorView != null ? graphEditorView.getChannel() : GraphEditorView.CHANNEL_POS;
            chPos.setTextColor(ch == GraphEditorView.CHANNEL_POS ? cAccent() : 0xFFA8B0BC);
            chRot.setTextColor(ch == GraphEditorView.CHANNEL_ROT ? cAccent() : 0xFFA8B0BC);
            chScl.setTextColor(ch == GraphEditorView.CHANNEL_SCALE ? cAccent() : 0xFFA8B0BC);
        };
        chPos.setOnClickListener(v -> { graphEditorView.setChannel(GraphEditorView.CHANNEL_POS); refreshChStyle.run(); });
        chRot.setOnClickListener(v -> { graphEditorView.setChannel(GraphEditorView.CHANNEL_ROT); refreshChStyle.run(); });
        chScl.setOnClickListener(v -> { graphEditorView.setChannel(GraphEditorView.CHANNEL_SCALE); refreshChStyle.run(); });
        chBox.addView(chPos);
        chBox.addView(makeSpacer(dp(3)));
        chBox.addView(chRot);
        chBox.addView(makeSpacer(dp(3)));
        chBox.addView(chScl);

        // Bottom preset strip (video-editor style easing presets)
        HorizontalScrollView presetScroll = new HorizontalScrollView(this);
        presetScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout presetRow = new LinearLayout(this);
        presetRow.setOrientation(LinearLayout.HORIZONTAL);
        presetRow.setGravity(Gravity.CENTER_VERTICAL);
        presetRow.setPadding(dp(2), dp(4), dp(2), 0);

        String[][] curvePresets = new String[][]{
            {"Linear",    "Linear", "0.00", "0.00", "1.00", "1.00"},
            {"Ease",      "Bezier", "0.42", "0.00", "0.58", "1.00"},
            {"Ease Out",  "Bezier", "0.16", "1.00", "0.30", "1.00"},
            {"Ease In",   "Bezier", "0.70", "0.00", "0.84", "0.00"},
            {"Snappy",    "Bezier", "0.85", "0.00", "0.15", "1.00"},
            {"Overshoot", "Bezier", "0.34", "1.56", "0.64", "1.00"},
            {"Bounce",    "Bounce", "0.42", "0.00", "0.58", "1.00"},
            {"Step",      "Step",   "0.00", "0.00", "1.00", "1.00"},
        };
        for (int i = 0; i < curvePresets.length; i++) {
            final String label = curvePresets[i][0];
            final String easeName = curvePresets[i][1];
            final float x1 = Float.parseFloat(curvePresets[i][2]);
            final float y1 = Float.parseFloat(curvePresets[i][3]);
            final float x2 = Float.parseFloat(curvePresets[i][4]);
            final float y2 = Float.parseFloat(curvePresets[i][5]);
            TextView chip = makeMiniChip(label, v -> {
                if (graphEditorView != null) {
                    graphEditorView.applyPreset(easeName, x1, y1, x2, y2);
                    showStudioToast("Curve: " + label);
                }
            });
            presetRow.addView(chip);
            presetRow.addView(makeSpacer(dp(4)));
        }
        TextView applyAllChip = makeMiniChip("All Keys", v -> {
            if (graphEditorView == null) return;
            float[] c = graphEditorView.getActiveCurve();
            String payload = String.format(Locale.US,
                "{\"cmd\":\"set_keyframe_curve\",\"all\":true,\"easing\":\"%s\",\"curve\":[%.3f,%.3f,%.3f,%.3f]}",
                graphEditorView.getActiveEasing(), c[0], c[1], c[2], c[3]);
            NativeBridge.execJson(payload);
            glView.reloadMesh();
            refreshTimelineUi();
            showStudioToast("Applied curve to all keyframes");
        });
        applyAllChip.setTextColor(cAccent());
        presetRow.addView(applyAllChip);
        presetScroll.addView(presetRow);

        Runnable refreshModeUi = () -> {
            boolean isCurve = graphEditorView == null || graphEditorView.getMode() == GraphEditorView.MODE_CURVE;
            btnCurve.setTextColor(isCurve ? cAccent() : 0xFFA8B0BC);
            btnValues.setTextColor(!isCurve ? cAccent() : 0xFFA8B0BC);
            segBox.setVisibility(isCurve ? View.VISIBLE : View.GONE);
            chBox.setVisibility(!isCurve ? View.VISIBLE : View.GONE);
            presetScroll.setVisibility(isCurve ? View.VISIBLE : View.GONE);
            refreshChStyle.run();
        };

        btnCurve.setOnClickListener(v -> {
            if (graphEditorView != null) graphEditorView.setMode(GraphEditorView.MODE_CURVE);
            refreshModeUi.run();
        });
        btnValues.setOnClickListener(v -> {
            if (graphEditorView != null) graphEditorView.setMode(GraphEditorView.MODE_VALUES);
            refreshModeUi.run();
        });

        bar.addView(btnCurve);
        bar.addView(makeSpacer(dp(3)));
        bar.addView(btnValues);
        bar.addView(makeSpacer(dp(6)));
        bar.addView(segBox);
        bar.addView(chBox);
        View spacer = new View(this);
        bar.addView(spacer, new LinearLayout.LayoutParams(0, 1, 1f));
        bar.addView(makeMiniChip("+Key", v -> dispatchAndNotify("anim_key_insert")));
        bar.addView(makeSpacer(dp(3)));
        bar.addView(makeMiniChip("-Key", v -> dispatchAndNotify("anim_key_delete")));
        wrap.addView(bar);

        graphEditorView = new GraphEditorView(this);
        graphEditorView.setAccentColor(cAccent());
        graphEditorView.setOnSegmentInfoListener(segLbl::setText);
        graphEditorView.setOnScrubListener(f -> {
            NativeBridge.setFrame((float) f);
            glView.reloadMesh();
            refreshTimelineUi();
        });
        graphEditorView.setOnCurveChangeListener((segFrame, easingName, x1, y1, x2, y2, commit) -> {
            String payload = String.format(Locale.US,
                "{\"cmd\":\"set_keyframe_curve\",\"frame\":%d,\"easing\":\"%s\",\"curve\":[%.3f,%.3f,%.3f,%.3f]}",
                segFrame, easingName, x1, y1, x2, y2);
            NativeBridge.execJson(payload);
            glView.reloadMesh();
            if (commit) refreshTimelineUi();
        });
        graphEditorView.setOnValueChangeListener((kf, chName, axis, val, commit) -> {
            String payload = String.format(Locale.US,
                "{\"cmd\":\"set_keyframe_value\",\"frame\":%d,\"channel\":\"%s\",\"axis\":%d,\"value\":%.4f}",
                kf, chName, axis, val);
            NativeBridge.execJson(payload);
            glView.reloadMesh();
            if (commit) refreshTimelineUi();
        });

        LinearLayout.LayoutParams gLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        graphEditorView.setMinimumHeight(dp(120));
        wrap.addView(graphEditorView, gLp);
        wrap.addView(presetScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        refreshModeUi.run();
        return wrap;
    }

    private ScrollView buildAnimatorPresetsPane() {
        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);

        // Motion Presets (Icon + 1-word label only)
        LinearLayout presetRow = new LinearLayout(this);
        presetRow.setOrientation(LinearLayout.HORIZONTAL);
        presetRow.addView(makeIconTile("anim_preset_turntable", "360°",
            () -> dispatchAndNotify("anim_preset_turntable")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        presetRow.addView(makeSpacer(dp(6)));
        presetRow.addView(makeIconTile("anim_preset_bounce", "Bounce",
            () -> dispatchAndNotify("anim_preset_bounce")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        presetRow.addView(makeSpacer(dp(6)));
        presetRow.addView(makeIconTile("anim_preset_float", "Float",
            () -> dispatchAndNotify("anim_preset_float")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        col.addView(presetRow, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Animator Tools Row (Icons + micro-labels)
        HorizontalScrollView toolsScroll = new HorizontalScrollView(this);
        toolsScroll.setHorizontalScrollBarEnabled(false);
        LinearLayout toolsRow = new LinearLayout(this);
        toolsRow.setOrientation(LinearLayout.HORIZONTAL);
        toolsRow.setGravity(Gravity.CENTER_VERTICAL);
        toolsRow.setPadding(0, dp(6), 0, 0);

        toolsRow.addView(makeIconMicroBtn("anim_key_insert", "+Key", () -> dispatchAndNotify("anim_key_insert"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_key_delete", "-Key", () -> dispatchAndNotify("anim_key_delete"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_cam_key", "Cam", () -> dispatchAndNotify("anim_cam_key"), null, null));
        toolsRow.addView(makeIconMicroBtn("anim_auto_key", "Rec", () -> dispatchAndNotify("anim_auto_key"),
            iv -> presetRecIcon = iv, tv -> presetRecLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_cam_track", "Track", () -> dispatchAndNotify("anim_cam_track"),
            iv -> presetCamTrackIcon = iv, tv -> presetCamTrackLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_onion", "Onion", () -> dispatchAndNotify("anim_onion"),
            iv -> presetOnionIcon = iv, tv -> presetOnionLbl = tv));
        toolsRow.addView(makeIconMicroBtn("anim_cycle_ease", "Bezier", () -> dispatchAndNotify("anim_cycle_ease"),
            null, tv -> presetEaseLbl = tv));
        toolsRow.addView(makeIconMicroBtn("fps", "24", () -> dispatchAndNotify("anim_cycle_fps"),
            null, tv -> presetFpsLbl = tv));

        toolsScroll.addView(toolsRow);
        col.addView(toolsScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        sv.addView(col);
        return sv;
    }

    private ScrollView buildAnimatorExportPane() {
        ScrollView sv = new ScrollView(this);
        sv.setVerticalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setPadding(0, dp(4), 0, 0);

        row.addView(makeIconTile("export_glb", "GLB",
            () -> saveExport("export_glb", activeProjectName + ".glb")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("export_fbx", "FBX",
            () -> saveExport("export_fbx", activeProjectName + ".fbx")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("export_usda", "USD",
            () -> saveExport("export_usda", activeProjectName + ".usda")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(makeSpacer(dp(6)));
        row.addView(makeIconTile("render_quad", "PNG",
            () -> saveExport("render_quad", activeProjectName + "_4view.png")),
            new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        sv.addView(row);
        return sv;
    }

    private interface ViewRef<T> { void set(T v); }

    private LinearLayout makeIconTile(String iconKey, String label, Runnable action) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setGravity(Gravity.CENTER);
        card.setPadding(dp(6), dp(9), dp(6), dp(8));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#282A2E"));
        bg.setCornerRadius(dp(8));
        bg.setStroke(dp(1), Color.parseColor("#4D5058"));
        card.setBackground(bg);

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, true));
        card.addView(iv, new LinearLayout.LayoutParams(dp(22), dp(22)));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(9.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.parseColor("#E6E8EC"));
        tv.setSingleLine(true);
        tv.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tLp.topMargin = dp(4);
        card.addView(tv, tLp);

        card.setOnClickListener(v -> action.run());
        return card;
    }

    private LinearLayout makeIconMicroBtn(String iconKey, String label, Runnable action,
                                          ViewRef<ImageView> iconOut, ViewRef<TextView> labelOut) {
        LinearLayout ll = new LinearLayout(this);
        ll.setOrientation(LinearLayout.VERTICAL);
        ll.setGravity(Gravity.CENTER);
        ll.setMinimumWidth(dp(34));
        ll.setPadding(dp(5), dp(3), dp(5), dp(3));

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#D4D8E0")));
        ll.addView(iv, new LinearLayout.LayoutParams(dp(16), dp(16)));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(8f);
        tv.setTypeface(Typeface.MONOSPACE);
        tv.setTextColor(Color.parseColor("#A8AEB8"));
        tv.setSingleLine(true);
        tv.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tLp.topMargin = dp(1);
        ll.addView(tv, tLp);

        if (iconOut != null) iconOut.set(iv);
        if (labelOut != null) labelOut.set(tv);

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.rightMargin = dp(2);
        ll.setLayoutParams(lp);
        ll.setOnClickListener(v -> action.run());
        return ll;
    }

    private LinearLayout makeDesktopSubTab(String iconKey, String label, final int tabIdx) {
        LinearLayout tab = new LinearLayout(this);
        tab.setOrientation(LinearLayout.HORIZONTAL);
        tab.setGravity(Gravity.CENTER_VERTICAL);
        tab.setPadding(dp(7), dp(3), dp(8), dp(3));
        tab.setTag(iconKey);

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#A4AAB4")));
        tab.addView(iv, new LinearLayout.LayoutParams(dp(13), dp(13)));

        TextView tv = new TextView(this);
        tv.setText(" " + label);
        tv.setTextSize(9.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.parseColor("#A4AAB4"));
        tv.setSingleLine(true);
        tab.addView(tv);

        tab.setOnClickListener(v -> {
            if (animWinCollapsed) toggleAnimatorCollapsed();
            selectAnimatorSubTab(tabIdx);
        });
        return tab;
    }

    private void selectAnimatorSubTab(int tabIdx) {
        animActiveSubTab = tabIdx;
        animPaneTimeline.setVisibility(tabIdx == 0 ? View.VISIBLE : View.GONE);
        animPaneGraph.setVisibility(tabIdx == 1 ? View.VISIBLE : View.GONE);
        animPanePresets.setVisibility(tabIdx == 2 ? View.VISIBLE : View.GONE);
        animPaneExport.setVisibility(tabIdx == 3 ? View.VISIBLE : View.GONE);
        styleDesktopSubTab(animSubTabTimeline, tabIdx == 0);
        styleDesktopSubTab(animSubTabGraph, tabIdx == 1);
        styleDesktopSubTab(animSubTabPresets, tabIdx == 2);
        styleDesktopSubTab(animSubTabExport, tabIdx == 3);
    }

    private void styleDesktopSubTab(LinearLayout tab, boolean active) {
        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(dp(6));
        int color = active ? Color.parseColor("#FF9A3C") : Color.parseColor("#A4AAB4");
        if (active) {
            bg.setColor(Color.parseColor("#1A1A1C"));
            bg.setStroke(dp(1), color);
        } else {
            bg.setColor(Color.TRANSPARENT);
        }
        tab.setBackground(bg);
        String iconKey = (String) tab.getTag();
        ((ImageView) tab.getChildAt(0)).setImageDrawable(new OutlineIconDrawable(this, iconKey, color));
        ((TextView) tab.getChildAt(1)).setTextColor(color);
    }

    private ImageView makeWinIconCtrl(String iconKey, View.OnClickListener l) {
        ImageView iv = new ImageView(this);
        int p = dp(4);
        iv.setPadding(p, p, p, p);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, Color.parseColor("#CFD4DC")));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#35373C"));
        bg.setCornerRadius(dp(5));
        iv.setBackground(bg);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(22), dp(22)));
        iv.setOnClickListener(l);
        return iv;
    }

    private void dockAnimatorWindow(boolean notify) {
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        animWinW = Math.min(screenW - dp(20), dp(540));
        animWinH = Math.min((int) (screenH * 0.40f), dp(172));
        animWinX = Math.max(dp(10), (screenW - animWinW) / 2);
        animWinY = Math.max(dp(80), screenH - animWinH - dp(76));
        animWinCollapsed = false;
        animWinInitialized = true;
        applyAnimatorWindowLayout();
        if (notify) showStudioToast("Docked");
    }

    private void toggleAnimatorCollapsed() {
        animWinCollapsed = !animWinCollapsed;
        applyAnimatorWindowLayout();
    }

    private void closeAnimatorWindow() {
        timelineOpen = false;
        timelinePanel.setVisibility(View.GONE);
        setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", false);
    }

    private void applyAnimatorWindowLayout() {
        if (timelinePanel == null) return;
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int minW = dp(264);
        int maxW = Math.max(minW, screenW - dp(12));
        int minH = dp(124);
        int maxH = Math.max(minH, (int) (screenH * 0.74f));

        animWinW = Math.max(minW, Math.min(maxW, animWinW));
        animWinH = Math.max(minH, Math.min(maxH, animWinH));

        int curH = animWinCollapsed ? dp(42) : animWinH;
        animWinX = Math.max(dp(4), Math.min(screenW - dp(80), animWinX));
        animWinY = Math.max(dp(80), Math.min(screenH - dp(44), animWinY));

        if (animWindowBody != null) {
            animWindowBody.setVisibility(animWinCollapsed ? View.GONE : View.VISIBLE);
        }
        if (animCornerGrip != null) {
            animCornerGrip.setVisibility(animWinCollapsed ? View.GONE : View.VISIBLE);
        }
        if (animCollapseBtn != null) {
            animCollapseBtn.setImageDrawable(new OutlineIconDrawable(
                this, animWinCollapsed ? "expand" : "collapse", Color.parseColor("#CFD4DC")));
        }

        FrameLayout.LayoutParams lp = (FrameLayout.LayoutParams) timelinePanel.getLayoutParams();
        if (lp == null) {
            lp = new FrameLayout.LayoutParams(animWinW, curH, Gravity.TOP | Gravity.START);
        }
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.width = animWinW;
        lp.height = curH;
        lp.leftMargin = animWinX;
        lp.topMargin = animWinY;
        timelinePanel.setLayoutParams(lp);
    }

    private void attachWindowDragTouch(View handle) {
        final float[] startRaw = new float[2];
        final int[] startPos = new int[2];
        handle.setOnTouchListener((v, e) -> {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRaw[0] = e.getRawX();
                    startRaw[1] = e.getRawY();
                    startPos[0] = animWinX;
                    startPos[1] = animWinY;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    animWinX = startPos[0] + Math.round(e.getRawX() - startRaw[0]);
                    animWinY = startPos[1] + Math.round(e.getRawY() - startRaw[1]);
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void attachTopResizeTouch(View handle) {
        final float[] startRawY = new float[1];
        final int[] startGeo = new int[2];
        handle.setOnTouchListener((v, e) -> {
            if (animWinCollapsed) return false;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRawY[0] = e.getRawY();
                    startGeo[0] = animWinY;
                    startGeo[1] = animWinH;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    int dy = Math.round(e.getRawY() - startRawY[0]);
                    int screenH = getResources().getDisplayMetrics().heightPixels;
                    int minH = dp(124);
                    int maxH = Math.max(minH, (int) (screenH * 0.74f));
                    int bottomEdge = startGeo[0] + startGeo[1];
                    int newY = Math.max(dp(80), Math.min(bottomEdge - minH, startGeo[0] + dy));
                    int newH = Math.max(minH, Math.min(maxH, bottomEdge - newY));
                    animWinY = bottomEdge - newH;
                    animWinH = newH;
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void attachCornerResizeTouch(View grip) {
        final float[] startRaw = new float[2];
        final int[] startSize = new int[2];
        grip.setOnTouchListener((v, e) -> {
            if (animWinCollapsed) return false;
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    startRaw[0] = e.getRawX();
                    startRaw[1] = e.getRawY();
                    startSize[0] = animWinW;
                    startSize[1] = animWinH;
                    timelinePanel.bringToFront();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    int dx = Math.round(e.getRawX() - startRaw[0]);
                    int dy = Math.round(e.getRawY() - startRaw[1]);
                    animWinW = startSize[0] + dx;
                    animWinH = startSize[1] + dy;
                    applyAnimatorWindowLayout();
                    return true;
                default:
                    return true;
            }
        });
    }

    private void toggleTimelinePanel() {
        timelineOpen = !timelineOpen;
        if (timelineOpen) {
            if (!animWinInitialized) dockAnimatorWindow(false);
            timelinePanel.setVisibility(View.VISIBLE);
            timelinePanel.bringToFront();
            setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", true);
            if (!"mode_animate".equals(activeMode)) {
                switchMode("mode_animate");
            } else {
                refreshTimelineUi();
            }
        } else {
            closeAnimatorWindow();
        }
    }

    private void refreshTimelineUi() {
        try {
            JSONObject tl = new JSONObject(NativeBridge.getTimelineJson());
            float frame = (float) tl.optDouble("frame", 1.0);
            int start = tl.optInt("start", 1);
            int end = tl.optInt("end", 120);
            int fps = tl.optInt("fps", 24);
            boolean playing = tl.optBoolean("playing", false);
            boolean autoKey = tl.optBoolean("auto_key", false);
            boolean onion = tl.optBoolean("onion_skin", false);
            boolean camTrack = tl.optBoolean("cam_track", false);
            String easing = tl.optString("easing", "Bezier");

            boolean wasPlaying = animPlaying;
            animPlaying = playing;
            if (playing && !wasPlaying) {
                uiHandler.removeCallbacks(playbackUiTicker);
                uiHandler.postDelayed(playbackUiTicker, 33);
            }

            int offIcon = Color.parseColor("#D4D8E0");
            int offLbl = Color.parseColor("#A8AEB8");
            int recCol = Color.parseColor("#FF4A4A");
            int cyanCol = Color.parseColor("#44C8F5");

            if (tlFrameBadge != null) {
                tlFrameBadge.setText(String.format(Locale.US, "%03d/%d", Math.round(frame), end));
                tlPlayIcon.setImageDrawable(new OutlineIconDrawable(this, playing ? "anim_pause" : "anim_play", true));
                tlPlayLbl.setText(playing ? "Pause" : "Play");
                tlFpsLbl.setText(String.valueOf(fps));
                tlEaseLbl.setText(easing);

                tlRecIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_auto_key", autoKey ? recCol : offIcon));
                tlRecLbl.setTextColor(autoKey ? recCol : offLbl);
                tlOnionIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_onion", onion ? cyanCol : offIcon));
                tlOnionLbl.setTextColor(onion ? cyanCol : offLbl);
                tlCamTrackIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_cam_track", camTrack ? cyanCol : offIcon));
                tlCamTrackLbl.setTextColor(camTrack ? cyanCol : offLbl);

                if (presetRecIcon != null) {
                    presetRecIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_auto_key", autoKey ? recCol : offIcon));
                    presetRecLbl.setTextColor(autoKey ? recCol : offLbl);
                    presetCamTrackIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_cam_track", camTrack ? cyanCol : offIcon));
                    presetCamTrackLbl.setTextColor(camTrack ? cyanCol : offLbl);
                    presetOnionIcon.setImageDrawable(new OutlineIconDrawable(this, "anim_onion", onion ? cyanCol : offIcon));
                    presetOnionLbl.setTextColor(onion ? cyanCol : offLbl);
                    presetEaseLbl.setText(easing);
                    presetFpsLbl.setText(String.valueOf(fps));
                }

                JSONArray okArr = tl.optJSONArray("obj_keys");
                int[] ok = new int[okArr != null ? okArr.length() : 0];
                for (int i = 0; i < ok.length; i++) ok[i] = okArr.getInt(i);

                JSONArray ckArr = tl.optJSONArray("cam_keys");
                int[] ck = new int[ckArr != null ? ckArr.length() : 0];
                for (int i = 0; i < ck.length; i++) ck[i] = ckArr.getInt(i);

                timelineScrubber.updateState(frame, start, end, ok, ck);
                if (graphEditorView != null) {
                    graphEditorView.updateFromTimelineJson(tl);
                }
            }
        } catch (Exception ignored) {}
    }

    // ==================== 100% CUSTOM MONOCHROME POPOVERS, MODALS & TOAST ====================

    private void showStudioToast(String msg) {
        if (msg == null || msg.isEmpty()) return;
        studioToastPill.setText(msg);
        studioToastPill.setVisibility(View.VISIBLE);
        if (hideToastTask != null) uiHandler.removeCallbacks(hideToastTask);
        hideToastTask = () -> studioToastPill.setVisibility(View.GONE);
        uiHandler.postDelayed(hideToastTask, 1800);
    }

    private void updateAiLivePill(String stepLabel) {
        if (aiLivePill == null) return;
        if (hideAiLivePillTask != null) uiHandler.removeCallbacks(hideAiLivePillTask);
        if (stepLabel == null || stepLabel.isEmpty()) {
            aiLivePill.setVisibility(View.GONE);
            return;
        }
        aiLivePill.setText("\u25CF " + stepLabel);
        aiLivePill.setVisibility(View.VISIBLE);
        hideAiLivePillTask = () -> {
            if (aiLivePill != null) aiLivePill.setVisibility(View.GONE);
        };
        uiHandler.postDelayed(hideAiLivePillTask, 2200);
    }

    private void dismissPopovers() {
        popoverOverlay.removeAllViews();
        popoverOverlay.setVisibility(View.GONE);
    }

    private void dismissModal() {
        modalOverlay.removeAllViews();
        modalOverlay.setVisibility(View.GONE);
    }

    // ==================== STUDIO LIGHTING & RENDER PANEL (v2.4.0) ====================

    private void showLightingRenderPanel(View anchor) {
        dismissPopovers();
        int[] loc = new int[2];
        anchor.getLocationInWindow(loc);
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int panelW = Math.min(dp(294), screenW - dp(16));
        int left = Math.max(dp(8), Math.min(loc[0], screenW - panelW - dp(8)));
        int top = Math.min(loc[1] + anchor.getHeight() + dp(3), screenH - dp(120));

        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setClickable(true);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cPanelBg(0xF5));
        bg.setCornerRadius(dp(12));
        bg.setStroke(dp(1), cBorder());
        card.setBackground(bg);
        card.setPadding(dp(10), dp(8), dp(10), dp(10));

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);

        try {
            JSONObject st = new JSONObject(NativeBridge.getLightingJson());
            int envPreset = st.optInt("env_preset", 0);
            float exp = (float) st.optDouble("exposure", 1.12);
            float ibl = (float) st.optDouble("ibl", 0.94);
            float ao = (float) st.optDouble("ao", 0.86);
            int sunAz = st.optInt("sun_az", 0);
            String resLbl = st.optString("res_label", "720p");
            boolean alphaBg = st.optBoolean("transparent_bg", false);
            boolean clayPass = st.optBoolean("clay_pass", false);
            boolean showGrid = st.optBoolean("show_grid", true);
            JSONArray lights = st.optJSONArray("lights");

            // 1. HDRI Environment Row
            body.addView(makePanelSectionLabel("HDRI"));
            LinearLayout envRow = new LinearLayout(this);
            envRow.setOrientation(LinearLayout.HORIZONTAL);
            String[] envNames = {"Studio", "Sunset", "Night", "Clay"};
            String[] envActs = {"light_env_studio", "light_env_sunset", "light_env_night", "light_env_clay"};
            for (int i = 0; i < 4; i++) {
                final String act = envActs[i];
                final boolean on = (envPreset == i);
                TextView chip = makeStudioToggleChip(envNames[i], on, v -> {
                    dispatchAndNotify(act);
                    showLightingRenderPanel(anchor);
                });
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                if (i > 0) lp.leftMargin = dp(4);
                envRow.addView(chip, lp);
            }
            body.addView(envRow);

            // 2. Exposure / IBL / Sun Azimuth / AO Row
            LinearLayout expRow = new LinearLayout(this);
            expRow.setOrientation(LinearLayout.HORIZONTAL);
            expRow.setGravity(Gravity.CENTER_VERTICAL);
            expRow.setPadding(0, dp(6), 0, dp(2));
            expRow.addView(makeWinIconCtrl("minus", v -> { dispatchAndNotify("light_exp_down"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeMiniMetric("Exp " + String.format(Locale.US, "%.2f", exp)));
            expRow.addView(makeWinIconCtrl("plus", v -> { dispatchAndNotify("light_exp_up"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeSpacer(dp(6)));
            expRow.addView(makeWinIconCtrl("minus", v -> { dispatchAndNotify("light_ibl_down"); showLightingRenderPanel(anchor); }));
            expRow.addView(makeMiniMetric("IBL " + String.format(Locale.US, "%.2f", ibl)));
            expRow.addView(makeWinIconCtrl("plus", v -> { dispatchAndNotify("light_ibl_up"); showLightingRenderPanel(anchor); }));
            body.addView(expRow);

            LinearLayout envToggleRow = new LinearLayout(this);
            envToggleRow.setOrientation(LinearLayout.HORIZONTAL);
            envToggleRow.setPadding(0, dp(4), 0, dp(6));
            TextView sunChip = makeStudioToggleChip("Sun " + sunAz + "°", false, v -> {
                dispatchAndNotify("light_sun_rot");
                showLightingRenderPanel(anchor);
            });
            TextView aoChip = makeStudioToggleChip(ao > 0.1f ? "AO ON" : "AO OFF", ao > 0.1f, v -> {
                dispatchAndNotify("light_ao_toggle");
                showLightingRenderPanel(anchor);
            });
            TextView rstChip = makeStudioToggleChip("Reset", false, v -> {
                dispatchAndNotify("light_reset");
                showLightingRenderPanel(anchor);
            });
            LinearLayout.LayoutParams lp1 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            LinearLayout.LayoutParams lp2 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            lp2.leftMargin = dp(4);
            LinearLayout.LayoutParams lp3 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.85f);
            lp3.leftMargin = dp(4);
            envToggleRow.addView(sunChip, lp1);
            envToggleRow.addView(aoChip, lp2);
            envToggleRow.addView(rstChip, lp3);
            body.addView(envToggleRow);

            // 3. Add Lights Row
            body.addView(makePanelSectionLabel("LIGHTS (MAX 4)"));
            LinearLayout addLightRow = new LinearLayout(this);
            addLightRow.setOrientation(LinearLayout.HORIZONTAL);
            addLightRow.setGravity(Gravity.CENTER);
            addLightRow.addView(makeIconMicroBtn("light_sun", "+Sun", () -> { dispatchAndNotify("add_light_sun"); showLightingRenderPanel(anchor); }, null, null));
            addLightRow.addView(makeIconMicroBtn("light_point", "+Point", () -> { dispatchAndNotify("add_light_point"); showLightingRenderPanel(anchor); }, null, null));
            addLightRow.addView(makeIconMicroBtn("light_spot", "+Spot", () -> { dispatchAndNotify("add_light_spot"); showLightingRenderPanel(anchor); }, null, null));
            addLightRow.addView(makeIconMicroBtn("light_area", "+Area", () -> { dispatchAndNotify("add_light_area"); showLightingRenderPanel(anchor); }, null, null));
            body.addView(addLightRow);

            // 4. Active Lights List
            if (lights != null) {
                for (int i = 0; i < lights.length(); i++) {
                    JSONObject li = lights.getJSONObject(i);
                    final long lid = li.getLong("id");
                    String lname = li.optString("name", "Light");
                    String lkind = li.optString("kind", "Sun");
                    boolean len = li.optBoolean("enabled", true);
                    float lint = (float) li.optDouble("intensity", 1.0);
                    JSONArray lc = li.optJSONArray("color");
                    int lcol = lc != null ? Color.rgb(
                        (int) (clamp01((float) lc.optDouble(0, 1.0)) * 255),
                        (int) (clamp01((float) lc.optDouble(1, 1.0)) * 255),
                        (int) (clamp01((float) lc.optDouble(2, 1.0)) * 255)
                    ) : Color.WHITE;

                    LinearLayout lrow = new LinearLayout(this);
                    lrow.setOrientation(LinearLayout.HORIZONTAL);
                    lrow.setGravity(Gravity.CENTER_VERTICAL);
                    lrow.setPadding(dp(4), dp(4), dp(4), dp(4));

                    String ikey = "Point".equals(lkind) ? "light_point"
                        : ("Spot".equals(lkind) ? "light_spot"
                        : ("Area".equals(lkind) ? "light_area" : "light_sun"));
                    ImageView liv = new ImageView(this);
                    liv.setImageDrawable(new OutlineIconDrawable(this, ikey, len));
                    lrow.addView(liv, new LinearLayout.LayoutParams(dp(15), dp(15)));

                    TextView ltv = new TextView(this);
                    ltv.setText(" " + lname);
                    ltv.setTextSize(10.5f);
                    ltv.setTextColor(len ? Color.WHITE : Color.parseColor("#666666"));
                    ltv.setSingleLine(true);
                    lrow.addView(ltv, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                    View cdot = new View(this);
                    GradientDrawable cbg = new GradientDrawable();
                    cbg.setColor(lcol);
                    cbg.setCornerRadius(dp(6));
                    cbg.setStroke(dp(1), Color.parseColor("#888888"));
                    cdot.setBackground(cbg);
                    cdot.setOnClickListener(v -> {
                        NativeBridge.cycleLightColor(lid);
                        glView.reloadMesh();
                        showLightingRenderPanel(anchor);
                    });
                    LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(dp(16), dp(16));
                    clp.rightMargin = dp(4);
                    lrow.addView(cdot, clp);

                    lrow.addView(makeWinIconCtrl("minus", v -> {
                        NativeBridge.stepLightIntensity(lid, -0.35f);
                        glView.reloadMesh();
                        showLightingRenderPanel(anchor);
                    }));
                    TextView itv = new TextView(this);
                    itv.setText(String.format(Locale.US, "%.1f", lint));
                    itv.setTextSize(9.5f);
                    itv.setTypeface(Typeface.MONOSPACE);
                    itv.setTextColor(Color.parseColor("#CCCCCC"));
                    itv.setPadding(dp(3), 0, dp(3), 0);
                    lrow.addView(itv);
                    lrow.addView(makeWinIconCtrl("plus", v -> {
                        NativeBridge.stepLightIntensity(lid, 0.35f);
                        glView.reloadMesh();
                        showLightingRenderPanel(anchor);
                    }));

                    ImageView eye = new ImageView(this);
                    eye.setPadding(dp(4), dp(4), dp(2), dp(4));
                    eye.setImageDrawable(new OutlineIconDrawable(this, len ? "eye_on" : "eye_off",
                        len ? Color.WHITE : Color.parseColor("#666666")));
                    eye.setOnClickListener(v -> {
                        NativeBridge.toggleLightEnabled(lid);
                        glView.reloadMesh();
                        showLightingRenderPanel(anchor);
                    });
                    lrow.addView(eye, new LinearLayout.LayoutParams(dp(22), dp(22)));
                    body.addView(lrow);
                }
            }

            // 5. Render Output Settings
            View sep = new View(this);
            sep.setBackgroundColor(Color.parseColor("#3A3A3A"));
            LinearLayout.LayoutParams sepLp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1));
            sepLp.topMargin = dp(6);
            sepLp.bottomMargin = dp(6);
            body.addView(sep, sepLp);

            body.addView(makePanelSectionLabel("RENDER"));
            LinearLayout rOptRow = new LinearLayout(this);
            rOptRow.setOrientation(LinearLayout.HORIZONTAL);
            TextView resChip = makeStudioToggleChip(resLbl, true, v -> {
                dispatchAndNotify("render_res_cycle");
                showLightingRenderPanel(anchor);
            });
            TextView bgChip = makeStudioToggleChip(alphaBg ? "Alpha" : "Studio", alphaBg, v -> {
                dispatchAndNotify("render_bg_toggle");
                showLightingRenderPanel(anchor);
            });
            TextView clayChip = makeStudioToggleChip("Clay", clayPass, v -> {
                dispatchAndNotify("render_clay_toggle");
                showLightingRenderPanel(anchor);
            });
            TextView gridChip = makeStudioToggleChip("Grid", showGrid, v -> {
                dispatchAndNotify("render_grid_toggle");
                showLightingRenderPanel(anchor);
            });
            for (int i = 0; i < 4; i++) {
                TextView c = i == 0 ? resChip : (i == 1 ? bgChip : (i == 2 ? clayChip : gridChip));
                LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                if (i > 0) rlp.leftMargin = dp(4);
                rOptRow.addView(c, rlp);
            }
            body.addView(rOptRow);

            LinearLayout rGoRow = new LinearLayout(this);
            rGoRow.setOrientation(LinearLayout.HORIZONTAL);
            rGoRow.setPadding(0, dp(6), 0, 0);
            TextView snapBtn = makeStudioToggleChip("Render PNG", true, v -> {
                dismissPopovers();
                dispatchAndNotify("render_snap");
            });
            TextView quadBtn = makeStudioToggleChip("4-View Sheet", false, v -> {
                dismissPopovers();
                dispatchAndNotify("render_quad");
            });
            LinearLayout.LayoutParams glp1 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            LinearLayout.LayoutParams glp2 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            glp2.leftMargin = dp(6);
            rGoRow.addView(snapBtn, glp1);
            rGoRow.addView(quadBtn, glp2);
            body.addView(rGoRow);
        } catch (Exception ignored) {}

        scroll.addView(body);
        card.addView(scroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(panelW, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = left;
        lp.topMargin = top;
        popoverOverlay.addView(card, lp);
        popoverOverlay.setVisibility(View.VISIBLE);
    }

    private TextView makePanelSectionLabel(String text) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(9f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setLetterSpacing(0.12f);
        tv.setTextColor(Color.parseColor("#888E98"));
        tv.setPadding(dp(2), dp(2), dp(2), dp(4));
        return tv;
    }

    private TextView makeMiniMetric(String text) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(9.5f);
        tv.setTypeface(Typeface.MONOSPACE);
        tv.setTextColor(Color.WHITE);
        tv.setGravity(Gravity.CENTER);
        tv.setLayoutParams(new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return tv;
    }

    private TextView makeStudioToggleChip(String text, boolean active, View.OnClickListener click) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(10f);
        tv.setTypeface(Typeface.MONOSPACE, active ? Typeface.BOLD : Typeface.NORMAL);
        tv.setTextColor(active ? cPillActiveFg() : Color.parseColor("#D8DCE2"));
        tv.setGravity(Gravity.CENTER);
        tv.setPadding(dp(4), dp(6), dp(4), dp(6));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(active ? cPillActiveBg() : cChipBg());
        bg.setCornerRadius(dp(7));
        bg.setStroke(dp(1), active ? cAccent() : cBorder());
        tv.setBackground(bg);
        tv.setOnClickListener(click);
        return tv;
    }

    private void showCustomMenu(View anchor, String title, MenuEntry[] entries) {
        dismissPopovers();
        int[] loc = new int[2];
        anchor.getLocationInWindow(loc);
        int screenW = getResources().getDisplayMetrics().widthPixels;
        int screenH = getResources().getDisplayMetrics().heightPixels;
        int menuW = dp(246);
        int left = Math.max(dp(8), Math.min(loc[0], screenW - menuW - dp(8)));
        int top = Math.min(loc[1] + anchor.getHeight() + dp(3), screenH - dp(120));

        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setClickable(true);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cPanelBg(0xF5));
        bg.setCornerRadius(dp(12));
        bg.setStroke(dp(1), cBorder());
        card.setBackground(bg);
        card.setPadding(dp(6), dp(6), dp(6), dp(6));

        TextView hdr = new TextView(this);
        hdr.setText(title.toUpperCase(Locale.US));
        hdr.setTextSize(9.5f);
        hdr.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        hdr.setLetterSpacing(0.14f);
        hdr.setTextColor(Color.parseColor("#888888"));
        hdr.setPadding(dp(10), dp(4), dp(10), dp(6));
        card.addView(hdr);

        View sep = new View(this);
        sep.setBackgroundColor(Color.parseColor("#3A3A3A"));
        card.addView(sep, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)));

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(0, dp(4), 0, dp(2));

        for (final MenuEntry e : entries) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(dp(10), dp(8), dp(10), dp(8));

            ImageView iv = new ImageView(this);
            iv.setLayoutParams(new LinearLayout.LayoutParams(dp(16), dp(16)));
            iv.setImageDrawable(new OutlineIconDrawable(this, e.iconKey, true));
            row.addView(iv);

            TextView lbl = new TextView(this);
            lbl.setText("  " + e.label);
            lbl.setTextSize(12.5f);
            lbl.setTextColor(Color.parseColor("#F0F0F0"));
            lbl.setSingleLine(true);
            row.addView(lbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            if (e.badge != null && !e.badge.isEmpty()) {
                TextView bd = new TextView(this);
                bd.setText(e.badge);
                bd.setTextSize(10f);
                bd.setTypeface(Typeface.MONOSPACE);
                bd.setTextColor(Color.parseColor("#8E94A0"));
                bd.setPadding(dp(6), 0, 0, 0);
                row.addView(bd);
            }

            row.setOnClickListener(v -> {
                dismissPopovers();
                e.action.run();
            });
            list.addView(row);
        }
        scroll.addView(list);

        int maxH = Math.max(dp(160), (int) (screenH * 0.72f) - top);
        card.addView(scroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        FrameLayout.LayoutParams cLp = new FrameLayout.LayoutParams(menuW, ViewGroup.LayoutParams.WRAP_CONTENT);
        cLp.leftMargin = left;
        cLp.topMargin = top;
        if (entries.length * dp(36) > maxH) cLp.height = maxH;
        popoverOverlay.addView(card, cLp);
        popoverOverlay.setVisibility(View.VISIBLE);
    }

    private interface TextConsumer { void accept(String s); }

    private void showCustomInputModal(String title, String initial, boolean numeric, String confirmLabel, TextConsumer onOk) {
        dismissModal();
        LinearLayout card = makeModalCard(title);

        EditText et = new EditText(this);
        et.setText(initial);
        et.setTextColor(Color.WHITE);
        et.setTextSize(13.5f);
        et.setTypeface(Typeface.MONOSPACE);
        et.setPadding(dp(12), dp(10), dp(12), dp(10));
        if (numeric) {
            et.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL | InputType.TYPE_NUMBER_FLAG_SIGNED);
        }
        GradientDrawable ebg = new GradientDrawable();
        ebg.setColor(Color.parseColor("#181818"));
        ebg.setCornerRadius(dp(8));
        ebg.setStroke(dp(1), Color.parseColor("#5A5A5A"));
        et.setBackground(ebg);
        LinearLayout.LayoutParams elp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        elp.topMargin = dp(10);
        elp.bottomMargin = dp(14);
        card.addView(et, elp);

        card.addView(makeModalButtons("Cancel", confirmLabel, () -> {
            String val = et.getText().toString().trim();
            dismissModal();
            onOk.accept(val);
        }));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(dp(290), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private void showCustomConfirmModal(String title, String body, String confirmLabel, Runnable onConfirm) {
        dismissModal();
        LinearLayout card = makeModalCard(title);

        TextView msg = new TextView(this);
        msg.setText(body);
        msg.setTextSize(12.5f);
        msg.setTextColor(Color.parseColor("#BDBDBD"));
        LinearLayout.LayoutParams mlp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        mlp.topMargin = dp(8);
        mlp.bottomMargin = dp(14);
        card.addView(msg, mlp);

        card.addView(makeModalButtons("Cancel", confirmLabel, () -> {
            dismissModal();
            onConfirm.run();
        }));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(dp(280), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private LinearLayout makeModalCard(String title) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setClickable(true);
        card.setPadding(dp(16), dp(14), dp(16), dp(14));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cPanelBg(0xF7));
        bg.setCornerRadius(dp(14));
        bg.setStroke(dp(1), cBorder());
        card.setBackground(bg);

        TextView tv = new TextView(this);
        tv.setText(title);
        tv.setTextSize(13.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.WHITE);
        card.addView(tv);
        return card;
    }

    private LinearLayout makeModalButtons(String cancelText, String okText, Runnable onOk) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.END);

        TextView cancel = new TextView(this);
        cancel.setText(cancelText);
        cancel.setTextSize(12f);
        cancel.setTextColor(Color.parseColor("#CCCCCC"));
        cancel.setPadding(dp(14), dp(8), dp(14), dp(8));
        GradientDrawable cbg = new GradientDrawable();
        cbg.setColor(Color.parseColor("#2E2E2E"));
        cbg.setCornerRadius(dp(8));
        cbg.setStroke(dp(1), Color.parseColor("#555555"));
        cancel.setBackground(cbg);
        cancel.setOnClickListener(v -> dismissModal());
        row.addView(cancel);

        row.addView(makeSpacer(dp(8)));

        TextView ok = new TextView(this);
        ok.setText(okText);
        ok.setTextSize(12f);
        ok.setTypeface(Typeface.DEFAULT_BOLD);
        ok.setTextColor(Color.parseColor("#141414"));
        ok.setPadding(dp(16), dp(8), dp(16), dp(8));
        GradientDrawable obg = new GradientDrawable();
        obg.setColor(Color.parseColor("#F2F2F2"));
        obg.setCornerRadius(dp(8));
        ok.setBackground(obg);
        ok.setOnClickListener(v -> onOk.run());
        row.addView(ok);

        return row;
    }

    // ==================== ROBLOX + BLENDER EXPLORER & INSPECTOR ====================

    private LinearLayout buildExplorerDrawer() {
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#EE202020"));
        bg.setStroke(dp(1), Color.parseColor("#5A5A5A"));
        bg.setCornerRadius(dp(12));
        panel.setBackground(bg);
        panel.setClickable(true);
        panel.setPadding(dp(8), dp(8), dp(8), dp(8));

        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        hdr.setPadding(dp(4), dp(2), dp(2), dp(6));

        ImageView exIco = new ImageView(this);
        exIco.setImageDrawable(new OutlineIconDrawable(this, "explorer", true));
        hdr.addView(exIco, new LinearLayout.LayoutParams(dp(15), dp(15)));

        explorerTitleTv = new TextView(this);
        explorerTitleTv.setText(" Scene");
        explorerTitleTv.setTextSize(10.5f);
        explorerTitleTv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        explorerTitleTv.setTextColor(Color.WHITE);
        hdr.addView(explorerTitleTv, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        multiSelBtn = makeWinIconCtrl("multiselect", v -> {
            multiSelectMode = !multiSelectMode;
            multiSelBtn.setImageDrawable(new OutlineIconDrawable(this, "multiselect",
                multiSelectMode ? Color.parseColor("#FF9A3C") : Color.parseColor("#B4BAC4")));
            refreshSceneUi();
            showStudioToast(multiSelectMode ? "Multi-Select: ON" : "Multi-Select: OFF");
        });
        hdr.addView(multiSelBtn);
        hdr.addView(makeSpacer(dp(3)));
        hdr.addView(makeWinIconCtrl("select_all", v -> {
            multiSelectMode = true;
            if (multiSelBtn != null) {
                multiSelBtn.setImageDrawable(new OutlineIconDrawable(this, "multiselect", Color.parseColor("#FF9A3C")));
            }
            NativeBridge.selectAllObjects();
            glView.reloadMesh();
            refreshSceneUi();
        }));
        hdr.addView(makeSpacer(dp(3)));
        hdr.addView(makeWinIconCtrl("plus", this::showAddMenu));
        hdr.addView(makeSpacer(dp(3)));
        hdr.addView(makeWinIconCtrl("close", v -> toggleExplorerDrawer()));
        panel.addView(hdr);

        ScrollView treeScroll = new ScrollView(this);
        treeScroll.setVerticalScrollBarEnabled(false);
        explorerTreeContainer = new LinearLayout(this);
        explorerTreeContainer.setOrientation(LinearLayout.VERTICAL);
        treeScroll.addView(explorerTreeContainer);
        panel.addView(treeScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 0.46f));

        View sep = new View(this);
        sep.setBackgroundColor(Color.parseColor("#444444"));
        LinearLayout.LayoutParams sepLp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1));
        sepLp.setMargins(0, dp(6), 0, dp(6));
        panel.addView(sep, sepLp);



        ScrollView propScroll = new ScrollView(this);
        propScroll.setVerticalScrollBarEnabled(false);
        inspectorContainer = new LinearLayout(this);
        inspectorContainer.setOrientation(LinearLayout.VERTICAL);
        propScroll.addView(inspectorContainer);
        panel.addView(propScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 0.54f));

        return panel;
    }

    private void toggleExplorerDrawer() {
        explorerOpen = !explorerOpen;
        explorerDrawer.setVisibility(explorerOpen ? View.VISIBLE : View.GONE);
        setTopTabHighlight(explorerTabIcon, explorerTabLabel, "explorer", explorerOpen);
        if (explorerOpen) refreshSceneUi();
    }

    private void refreshSceneUi() {
        if (topProjectTitleLabel != null) {
            topProjectTitleLabel.setText(activeProjectName + " - ForgeMesh");
        }
        refreshTimelineUi();
        try {
            JSONObject root = new JSONObject(NativeBridge.getSceneHierarchyJson());
            JSONArray objs = root.getJSONArray("objects");
            String mode = root.optString("mode", "object");
            int tv = root.optInt("total_verts", 0);
            int tf = root.optInt("total_faces", 0);
            int tt = root.optInt("total_tris", 0);
            int sf = root.optInt("sel_faces", 0);
            int sv = root.optInt("sel_verts", 0);
            int frame = root.optInt("frame", 1);
            int fps = root.optInt("fps", 24);
            int selCount = root.optInt("selected_count", 0);
            boolean knifeActive = root.optBoolean("knife_active", false);
            boolean knifeMid = root.optBoolean("knife_mid", false);
            int knifeAxis = root.optInt("knife_axis", -1);
            boolean knifeAngle = root.optBoolean("knife_angle", false);
            boolean knifeThru = root.optBoolean("knife_thru", false);
            updateKnifeHudUi(knifeActive, knifeMid, knifeThru, knifeAxis, knifeAngle);
            long primarySelId = root.optLong("selected_id", -1L);

            JSONObject selectedObj = null;
            for (int i = 0; i < objs.length(); i++) {
                JSONObject o = objs.getJSONObject(i);
                if (o.optLong("id", -2L) == primarySelId) { selectedObj = o; break; }
                if (selectedObj == null && o.optBoolean("selected", false)) { selectedObj = o; }
            }

            String selName = selCount > 1
                ? (selCount + " sel")
                : (selectedObj != null ? selectedObj.optString("name", "None") : "None");
            if ("edit".equals(mode)) {
                statsBadge.setText(selName + " · " + sf + "f " + sv + "v");
            } else if ("animate".equals(mode)) {
                statsBadge.setText(selName + " · F" + frame + " · " + fps + "fps");
            } else {
                statsBadge.setText(selName + " · " + tv + "v " + tf + "f");
            }

            if (!explorerOpen) return;

            if (explorerTitleTv != null) {
                explorerTitleTv.setText(selCount > 1 ? (" Scene · " + selCount + " sel") : " Scene");
            }
            explorerTreeContainer.removeAllViews();

            // First-class VFX state fetched once so VFX nodes can nest inside Groups too
            JSONObject vfxState = fetchVfxState();
            JSONArray vfxEmitters = vfxState != null ? vfxState.optJSONArray("emitters") : null;
            int vfxSelIdx = vfxState != null ? vfxState.optInt("selected_idx", 0) : 0;
            if (vfxEmitters == null || vfxEmitters.length() == 0) {
                vfxNodeSelected = false;
            }

            // Compact Explorer Grouping Toolbar (+ Group, Ungroup, Parent, Multi)
            HorizontalScrollView grpHs = new HorizontalScrollView(this);
            grpHs.setHorizontalScrollBarEnabled(false);
            LinearLayout grpBar = new LinearLayout(this);
            grpBar.setOrientation(LinearLayout.HORIZONTAL);
            grpBar.setPadding(0, 0, 0, dp(5));

            grpBar.addView(makeMiniActionChip(selCount > 0 && !vfxNodeSelected ? "+ Group (" + selCount + ")" : "+ Group", true, v -> {
                if (selCount > 0 && !vfxNodeSelected) {
                    NativeBridge.execJson("{\"cmd\":\"group_selected\"}");
                    multiSelectMode = false;
                    glView.reloadMesh();
                    refreshSceneUi();
                    showStudioToast("Grouped " + selCount + " item(s)");
                } else {
                    createEmptyGroupNode();
                }
            }));
            grpBar.addView(makeSpacer(dp(4)));

            boolean canUngroup = !vfxNodeSelected && selectedObj != null &&
                ("group".equals(selectedObj.optString("kind", "")) || selectedObj.optLong("parent_id", -1L) > 0);
            if (canUngroup) {
                final long selObjId = selectedObj.optLong("id", -1L);
                final boolean isGrp = "group".equals(selectedObj.optString("kind", ""));
                grpBar.addView(makeMiniActionChip(isGrp ? "Ungroup" : "Unparent", false, v -> {
                    if (isGrp) {
                        NativeBridge.execJson("{\"cmd\":\"ungroup\",\"id\":" + selObjId + "}");
                        showStudioToast("Ungrouped");
                    } else {
                        NativeBridge.execJson("{\"cmd\":\"set_parent\",\"id\":" + selObjId + ",\"parent_id\":0}");
                        showStudioToast("Moved to Root");
                    }
                    glView.reloadMesh();
                    refreshSceneUi();
                }));
                grpBar.addView(makeSpacer(dp(4)));
            }

            if (selectedObj != null || vfxNodeSelected) {
                final JSONObject finalSelObj = selectedObj;
                final JSONArray finalObjs = objs;
                grpBar.addView(makeMiniActionChip("Parent", false, v -> {
                    if (vfxNodeSelected) {
                        showMoveToGroupModal(-1L, true, finalObjs);
                    } else if (finalSelObj != null) {
                        showMoveToGroupModal(finalSelObj.optLong("id", -1L), false, finalObjs);
                    }
                }));
                grpBar.addView(makeSpacer(dp(4)));
            }

            grpBar.addView(makeMiniActionChip(multiSelectMode ? "Multi: ON" : "Multi", multiSelectMode, v -> {
                multiSelectMode = !multiSelectMode;
                refreshSceneUi();
            }));
            if (selectedObj != null || vfxNodeSelected || selCount > 0) {
                grpBar.addView(makeSpacer(dp(4)));
                grpBar.addView(makeMiniActionChip("Deselect", false, v -> {
                    vfxNodeSelected = false;
                    multiSelectMode = false;
                    NativeBridge.clearSelection();
                    glView.reloadMesh();
                    refreshSceneUi();
                    showStudioToast("Deselected");
                }));
            }
            grpHs.addView(grpBar);
            explorerTreeContainer.addView(grpHs);

            // Build parent -> children maps for recursive collapsible Explorer tree
            java.util.HashMap<Long, JSONObject> objById = new java.util.HashMap<>();
            java.util.HashMap<Long, java.util.ArrayList<JSONObject>> childrenMap = new java.util.HashMap<>();
            java.util.ArrayList<JSONObject> roots = new java.util.ArrayList<>();
            for (int i = 0; i < objs.length(); i++) {
                JSONObject o = objs.getJSONObject(i);
                objById.put(o.getLong("id"), o);
            }
            for (int i = 0; i < objs.length(); i++) {
                JSONObject o = objs.getJSONObject(i);
                long pid = o.isNull("parent_id") ? -1L : o.optLong("parent_id", -1L);
                if (pid > 0 && objById.containsKey(pid) && pid != o.getLong("id")) {
                    java.util.ArrayList<JSONObject> list = childrenMap.get(pid);
                    if (list == null) { list = new java.util.ArrayList<>(); childrenMap.put(pid, list); }
                    list.add(o);
                } else {
                    roots.add(o);
                }
            }

            java.util.HashMap<Long, java.util.ArrayList<Integer>> vfxByParent = new java.util.HashMap<>();
            java.util.ArrayList<Integer> rootVfx = new java.util.ArrayList<>();
            if (vfxEmitters != null) {
                for (int vi = 0; vi < vfxEmitters.length(); vi++) {
                    JSONObject vo = vfxEmitters.optJSONObject(vi);
                    if (vo == null) continue;
                    long pid = vo.isNull("parent_id") ? -1L : vo.optLong("parent_id", -1L);
                    if (pid > 0 && objById.containsKey(pid)) {
                        java.util.ArrayList<Integer> list = vfxByParent.get(pid);
                        if (list == null) { list = new java.util.ArrayList<>(); vfxByParent.put(pid, list); }
                        list.add(vi);
                    } else {
                        rootVfx.add(vi);
                    }
                }
            }

            for (JSONObject rObj : roots) {
                addExplorerObjectTreeRows(rObj, 0, selCount, objs, childrenMap, vfxEmitters, vfxSelIdx, vfxByParent);
            }
            for (int vi : rootVfx) {
                addExplorerVfxRow(vfxEmitters.optJSONObject(vi), vi, vfxSelIdx, 0, objs);
            }

            // Expand Explorer drawer slightly when editing a VFX node so Curve/Seq/Node graphs fit comfortably
            if (explorerDrawer != null && explorerDrawer.getLayoutParams() instanceof FrameLayout.LayoutParams) {
                FrameLayout.LayoutParams elp = (FrameLayout.LayoutParams) explorerDrawer.getLayoutParams();
                int targetW = vfxNodeSelected ? dp(296) : dp(242);
                if (elp.width != targetW) {
                    elp.width = targetW;
                    explorerDrawer.setLayoutParams(elp);
                }
            }

            inspectorContainer.removeAllViews();
            if (vfxNodeSelected && vfxState != null) {
                populateVfxNodeInspector(inspectorContainer, vfxState);
                return;
            }
            if (selectedObj == null) {
                TextView none = new TextView(this);
                none.setText("No selection");
                none.setTextSize(11.5f);
                none.setTextColor(Color.parseColor("#808080"));
                inspectorContainer.addView(none);
                return;
            }

            final long selId = selectedObj.getLong("id");
            final String selObjName = selectedObj.getString("name");
            final String selKind = selectedObj.optString("kind", "mesh");
            final JSONArray pos = selectedObj.getJSONArray("pos");
            final JSONArray rot = selectedObj.getJSONArray("rot");
            final JSONArray scl = selectedObj.getJSONArray("scale");
            final JSONArray col = selectedObj.getJSONArray("color");
            final JSONArray emCol = selectedObj.optJSONArray("emissive");
            final float met = (float) selectedObj.optDouble("metallic", 0.1);
            final float rough = (float) selectedObj.optDouble("roughness", 0.45);
            final float camFov = (float) selectedObj.optDouble("fov", 42.0);
            final float lightInt = (float) selectedObj.optDouble("intensity", 2.0);
            final boolean smooth = selectedObj.optBoolean("smooth", false);
            final boolean hasTex = selectedObj.optBoolean("has_texture", false);

            final float px = (float) pos.getDouble(0), py = (float) pos.getDouble(1), pz = (float) pos.getDouble(2);
            final float rx = (float) rot.getDouble(0), ry = (float) rot.getDouble(1), rz = (float) rot.getDouble(2);
            final float sx = (float) scl.getDouble(0), sy = (float) scl.getDouble(1), sz = (float) scl.getDouble(2);
            final float cr = (float) col.getDouble(0), cg = (float) col.getDouble(1), cb = (float) col.getDouble(2);
            final float er = emCol != null ? (float) emCol.optDouble(0, 0.0) : 0.0f;
            final float eg = emCol != null ? (float) emCol.optDouble(1, 0.0) : 0.0f;
            final float eb = emCol != null ? (float) emCol.optDouble(2, 0.0) : 0.0f;

            LinearLayout actRow = new LinearLayout(this);
            actRow.setOrientation(LinearLayout.HORIZONTAL);
            actRow.setGravity(Gravity.CENTER);
            if (selCount >= 2) {
                actRow.addView(makeIconMicroBtn("join_all", "Join", () -> dispatchAndNotify("join_all"), null, null));
            } else {
                actRow.addView(makeIconMicroBtn("rename", "Name", () -> showRenameModal(selId, selObjName), null, null));
            }
            actRow.addView(makeIconMicroBtn("duplicate", "Dup", () -> dispatchAndNotify("duplicate"), null, null));
            actRow.addView(makeIconMicroBtn("toggle_shade", smooth ? "Smooth" : "Flat", () -> dispatchAndNotify("toggle_shade"), null, null));
            actRow.addView(makeIconMicroBtn("delete_obj", "Del", () -> dispatchAndNotify("delete_obj"), null, null));
            LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            alp.bottomMargin = dp(4);
            inspectorContainer.addView(actRow, alp);

            inspectorContainer.addView(makePropStepper("Pos X", px, 0.25f, val -> applyTransform(selId, val, py, pz, rx, ry, rz, sx, sy, sz)));
            inspectorContainer.addView(makePropStepper("Pos Y", py, 0.25f, val -> applyTransform(selId, px, val, pz, rx, ry, rz, sx, sy, sz)));
            inspectorContainer.addView(makePropStepper("Pos Z", pz, 0.25f, val -> applyTransform(selId, px, py, val, rx, ry, rz, sx, sy, sz)));
            inspectorContainer.addView(makePropStepper("Rot X", rx, 15.0f, val -> applyTransform(selId, px, py, pz, val, ry, rz, sx, sy, sz)));
            inspectorContainer.addView(makePropStepper("Rot Y", ry, 15.0f, val -> applyTransform(selId, px, py, pz, rx, val, rz, sx, sy, sz)));
            inspectorContainer.addView(makePropStepper("Rot Z", rz, 15.0f, val -> applyTransform(selId, px, py, pz, rx, ry, val, sx, sy, sz)));

            if ("camera".equals(selKind)) {
                inspectorContainer.addView(makePropStepper("FOV", camFov, 5.0f, val -> {
                    float f = Math.max(15.0f, Math.min(120.0f, val));
                    execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"set_material_ex\",\"id\":%d,\"fov_deg\":%.2f}", selId, f));
                }));
                LinearLayout camRow = new LinearLayout(this);
                camRow.setOrientation(LinearLayout.HORIZONTAL);
                camRow.setPadding(0, dp(4), 0, dp(4));
                camRow.addView(makeMiniChip("Toggle POV", v -> dispatchAndNotify("cam_pov")));
                camRow.addView(makeSpacer(dp(4)));
                camRow.addView(makeMiniChip("Align View", v -> dispatchAndNotify("cam_align_view")));
                inspectorContainer.addView(camRow);
            } else if (selKind.startsWith("light_")) {
                inspectorContainer.addView(makePropStepper("Power", lightInt, 0.5f, val -> {
                    float p = Math.max(0.0f, Math.min(20.0f, val));
                    execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"set_material_ex\",\"id\":%d,\"intensity\":%.2f}", selId, p));
                }));
            } else {
                inspectorContainer.addView(makePropStepper("Scl X", sx, 0.15f, val -> applyTransform(selId, px, py, pz, rx, ry, rz, Math.max(0.05f, val), sy, sz)));
                inspectorContainer.addView(makePropStepper("Scl Y", sy, 0.15f, val -> applyTransform(selId, px, py, pz, rx, ry, rz, sx, Math.max(0.05f, val), sz)));
                inspectorContainer.addView(makePropStepper("Scl Z", sz, 0.15f, val -> applyTransform(selId, px, py, pz, rx, ry, rz, sx, sy, Math.max(0.05f, val))));
                inspectorContainer.addView(makePropStepper("Metal", met, 0.10f, val -> applyMaterial(selId, cr, cg, cb, clamp01(val), rough)));
                inspectorContainer.addView(makePropStepper("Rough", rough, 0.10f, val -> applyMaterial(selId, cr, cg, cb, met, Math.max(0.05f, clamp01(val)))));
            }

            // Color Palette (12 Swatches + Advanced HSV/RGB/Hex Picker)
            if (!"camera".equals(selKind)) {
                TextView colHdr = new TextView(this);
                colHdr.setText(selKind.startsWith("light_") ? "LIGHT COLOR" : "COLOR & PALETTE");
                colHdr.setTextSize(9.5f);
                colHdr.setTextColor(Color.parseColor("#888888"));
                colHdr.setPadding(0, dp(6), 0, dp(3));
                inspectorContainer.addView(colHdr);

                float[][] swatches = {
                    {0.92f, 0.93f, 0.96f}, {0.58f, 0.60f, 0.65f}, {0.22f, 0.24f, 0.28f},
                    {0.92f, 0.24f, 0.26f}, {0.96f, 0.54f, 0.16f}, {0.95f, 0.80f, 0.22f},
                    {0.22f, 0.76f, 0.42f}, {0.16f, 0.74f, 0.82f}, {0.26f, 0.54f, 0.96f},
                    {0.62f, 0.34f, 0.92f}, {0.92f, 0.36f, 0.66f}, {0.62f, 0.42f, 0.26f}
                };
                for (int rowIdx = 0; rowIdx < 2; rowIdx++) {
                    LinearLayout swatchRow = new LinearLayout(this);
                    swatchRow.setOrientation(LinearLayout.HORIZONTAL);
                    swatchRow.setPadding(0, dp(2), 0, dp(2));
                    for (int ci = 0; ci < 6; ci++) {
                        final float[] sw = swatches[rowIdx * 6 + ci];
                        View dot = new View(this);
                        GradientDrawable db = new GradientDrawable();
                        db.setColor(Color.rgb((int)(sw[0]*255), (int)(sw[1]*255), (int)(sw[2]*255)));
                        db.setCornerRadius(dp(5));
                        db.setStroke(dp(1), Color.parseColor("#777777"));
                        dot.setBackground(db);
                        LinearLayout.LayoutParams dlp = new LinearLayout.LayoutParams(0, dp(20), 1f);
                        dlp.rightMargin = (ci < 5) ? dp(4) : 0;
                        dot.setOnClickListener(v -> applyMaterial(selId, sw[0], sw[1], sw[2], met, rough));
                        swatchRow.addView(dot, dlp);
                    }
                    inspectorContainer.addView(swatchRow);
                }

                LinearLayout pickRow = new LinearLayout(this);
                pickRow.setOrientation(LinearLayout.HORIZONTAL);
                pickRow.setPadding(0, dp(4), 0, dp(4));
                pickRow.addView(makeMiniChip("Pick Color...", v -> showColorPickerModal(
                    selKind.startsWith("light_") ? "Light Color" : "Base Color",
                    cr, cg, cb, (nr, ng, nb) -> applyMaterial(selId, nr, ng, nb, met, rough))));
                if (!selKind.startsWith("light_")) {
                    pickRow.addView(makeSpacer(dp(4)));
                    pickRow.addView(makeMiniChip("Glow Color...", v -> showColorPickerModal(
                        "Emissive Glow",
                        (er + eg + eb > 0.01f) ? er : cr,
                        (er + eg + eb > 0.01f) ? eg : cg,
                        (er + eg + eb > 0.01f) ? eb : cb,
                        (nr, ng, nb) -> execJsonAndRefresh(String.format(
                            Locale.US, "{\"cmd\":\"set_material_ex\",\"id\":%d,\"emissive\":[%.4f,%.4f,%.4f]}", selId, nr, ng, nb)))));
                }
                inspectorContainer.addView(pickRow);
            }

            // Blender Texture Settings & Tools Suite — All 10 Categories (v6.0.0)
            if ("mesh".equals(selKind)) {
                buildBlenderTextureSuite(inspectorContainer, selId, hasTex, cr, cg, cb);
            }

            // Bone Outliner & Live Pose Inspector (v2.5.0)
            JSONObject rigJson = new JSONObject(NativeBridge.getRigJson());
            JSONArray bonesArr = rigJson.optJSONArray("bones");
            int bCount = rigJson.optInt("bone_count", 0);
            int selBone = rigJson.optInt("selected_bone", -1);
            if ("rig".equals(mode) || bCount > 0) {
                View bSep = new View(this);
                bSep.setBackgroundColor(Color.parseColor("#444444"));
                LinearLayout.LayoutParams bSepLp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1));
                bSepLp.topMargin = dp(6);
                bSepLp.bottomMargin = dp(6);
                inspectorContainer.addView(bSep, bSepLp);

                inspectorContainer.addView(makePanelSectionLabel("BONES (" + bCount + ")"));

                LinearLayout bActRow = new LinearLayout(this);
                bActRow.setOrientation(LinearLayout.HORIZONTAL);
                bActRow.setGravity(Gravity.CENTER);
                bActRow.addView(makeIconMicroBtn("bone_add", "+Bone", () -> dispatchAndNotify("bone_add"), null, null));
                bActRow.addView(makeIconMicroBtn("bone_extrude", "Ext", () -> dispatchAndNotify("bone_extrude"), null, null));
                bActRow.addView(makeIconMicroBtn("bone_bind", "Bind", () -> dispatchAndNotify("bone_bind"), null, null));
                bActRow.addView(makeIconMicroBtn("bone_humanoid", "Rig", () -> dispatchAndNotify("bone_humanoid"), null, null));
                LinearLayout.LayoutParams balp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                balp.bottomMargin = dp(4);
                inspectorContainer.addView(bActRow, balp);

                JSONObject activeBone = null;
                if (bonesArr != null) {
                    for (int bi = 0; bi < bonesArr.length(); bi++) {
                        JSONObject bo = bonesArr.getJSONObject(bi);
                        final int bIdx = bo.getInt("index");
                        String bName = bo.optString("name", "Bone");
                        int bDepth = bo.optInt("depth", 0);
                        boolean bSel = (bIdx == selBone);
                        if (bSel) activeBone = bo;

                        LinearLayout brow = new LinearLayout(this);
                        brow.setOrientation(LinearLayout.HORIZONTAL);
                        brow.setGravity(Gravity.CENTER_VERTICAL);
                        brow.setPadding(dp(6 + Math.min(bDepth, 4) * 10), dp(4), dp(6), dp(4));
                        GradientDrawable brbg = new GradientDrawable();
                        brbg.setColor(bSel ? Color.parseColor("#2A3A40") : Color.TRANSPARENT);
                        brbg.setCornerRadius(dp(6));
                        if (bSel) brbg.setStroke(dp(1), Color.parseColor("#38E0FF"));
                        brow.setBackground(brbg);

                        ImageView biv = new ImageView(this);
                        biv.setImageDrawable(new OutlineIconDrawable(this, "bone_select",
                            bSel ? Color.parseColor("#38E0FF") : Color.parseColor("#B4BAC4")));
                        brow.addView(biv, new LinearLayout.LayoutParams(dp(13), dp(13)));

                        TextView btv = new TextView(this);
                        btv.setText(" " + bName);
                        btv.setTextSize(10.5f);
                        btv.setTextColor(bSel ? Color.WHITE : Color.parseColor("#CCCCCC"));
                        btv.setSingleLine(true);
                        brow.addView(btv, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                        brow.setOnClickListener(v -> {
                            NativeBridge.selectBone(bIdx);
                            glView.reloadMesh();
                            refreshSceneUi();
                        });
                        LinearLayout.LayoutParams brlp = new LinearLayout.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                        brlp.bottomMargin = dp(2);
                        inspectorContainer.addView(brow, brlp);
                    }
                }

                if (activeBone != null) {
                    final int bIdx = activeBone.getInt("index");
                    JSONArray bRot = activeBone.getJSONArray("rot");
                    JSONArray bTail = activeBone.getJSONArray("tail");
                    final float brx = (float) bRot.getDouble(0), bry = (float) bRot.getDouble(1), brz = (float) bRot.getDouble(2);
                    final float btx = (float) bTail.getDouble(0), bty = (float) bTail.getDouble(1), btz = (float) bTail.getDouble(2);

                    inspectorContainer.addView(makePropStepper("RX", brx, 10.0f, val -> {
                        NativeBridge.setBonePose(bIdx, val, bry, brz); glView.reloadMesh(); refreshSceneUi();
                    }));
                    inspectorContainer.addView(makePropStepper("RY", bry, 10.0f, val -> {
                        NativeBridge.setBonePose(bIdx, brx, val, brz); glView.reloadMesh(); refreshSceneUi();
                    }));
                    inspectorContainer.addView(makePropStepper("RZ", brz, 10.0f, val -> {
                        NativeBridge.setBonePose(bIdx, brx, bry, val); glView.reloadMesh(); refreshSceneUi();
                    }));
                    inspectorContainer.addView(makePropStepper("TX", btx, 0.20f, val -> {
                        NativeBridge.setBoneTail(bIdx, val, bty, btz); glView.reloadMesh(); refreshSceneUi();
                    }));
                    inspectorContainer.addView(makePropStepper("TY", bty, 0.20f, val -> {
                        NativeBridge.setBoneTail(bIdx, btx, val, btz); glView.reloadMesh(); refreshSceneUi();
                    }));
                }
            }

            // Update F-Curve Graph Editor live
            if (graphEditorView != null) {
                int totF = root.optInt("total_frames", 120);
                refreshTimelineUi();
            }

            // v5.1.0 Blender-style Rigid Body Physics Engine Inspector Section
            if (selectedObj != null) {
                boolean physLive = root.optBoolean("physics_live", false);
                double physGrav = root.optDouble("phys_gravity", -9.81);
                boolean physFloor = root.optBoolean("phys_floor", true);
                String pType = root.optString("sel_phys_type", "None");
                String pShape = root.optString("sel_phys_shape", "Auto");
                float pMass = (float) root.optDouble("sel_phys_mass", 1.0);
                float pBounce = (float) root.optDouble("sel_phys_bounce", 0.35);
                float pFric = (float) root.optDouble("sel_phys_friction", 0.50);

                TextView phHdr = new TextView(this);
                phHdr.setText(physLive ? "PHYSICS · SIMULATING" : "PHYSICS (RIGID BODY)");
                phHdr.setTextSize(9.5f);
                phHdr.setTextColor(physLive ? cAccent() : Color.parseColor("#888888"));
                phHdr.setPadding(0, dp(8), 0, dp(3));
                inspectorContainer.addView(phHdr);

                LinearLayout phCtrlRow = new LinearLayout(this);
                phCtrlRow.setOrientation(LinearLayout.HORIZONTAL);
                TextView btnSim = makeMiniChip(physLive ? "⏸ Pause" : "▶ Sim", v -> {
                    String res = NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"toggle\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                    try {
                        JSONObject jo = new JSONObject(res);
                        showStudioToast(jo.optString("msg", jo.optString("error", "Physics")));
                    } catch (Exception ignored) {}
                });
                if (physLive) btnSim.setTextColor(cAccent());
                phCtrlRow.addView(btnSim);
                phCtrlRow.addView(makeSpacer(dp(3)));
                phCtrlRow.addView(makeMiniChip("↺ Reset", v -> {
                    NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"reset\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                    showStudioToast("Physics Reset");
                }));
                phCtrlRow.addView(makeSpacer(dp(3)));
                phCtrlRow.addView(makeMiniChip("Step", v -> {
                    NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"step\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                }));
                phCtrlRow.addView(makeSpacer(dp(3)));
                phCtrlRow.addView(makeMiniChip("Bake", v -> {
                    String res = NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"bake\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                    refreshTimelineUi();
                    try {
                        JSONObject jo = new JSONObject(res);
                        showStudioToast(jo.optString("msg", "Baked Physics Keyframes"));
                    } catch (Exception ignored) {}
                }));
                inspectorContainer.addView(phCtrlRow);

                LinearLayout phTypeRow = new LinearLayout(this);
                phTypeRow.setOrientation(LinearLayout.HORIZONTAL);
                phTypeRow.setPadding(0, dp(4), 0, 0);
                String[][] bodyTypes = new String[][]{{"Off", "None"}, {"Active", "Active"}, {"Passive", "Passive"}};
                for (int bi = 0; bi < bodyTypes.length; bi++) {
                    final String bLbl = bodyTypes[bi][0];
                    final String bVal = bodyTypes[bi][1];
                    TextView chip = makeMiniChip(bLbl, v -> {
                        NativeBridge.execJson("{\"cmd\":\"set_physics\",\"body_type\":\"" + bVal + "\"}");
                        glView.reloadMesh();
                        refreshSceneUi();
                        showStudioToast("Rigid Body: " + bLbl);
                    });
                    if (bVal.equalsIgnoreCase(pType)) chip.setTextColor(cAccent());
                    phTypeRow.addView(chip);
                    if (bi < bodyTypes.length - 1) phTypeRow.addView(makeSpacer(dp(3)));
                }
                inspectorContainer.addView(phTypeRow);

                if (!"None".equalsIgnoreCase(pType)) {
                    LinearLayout phShapeRow = new LinearLayout(this);
                    phShapeRow.setOrientation(LinearLayout.HORIZONTAL);
                    phShapeRow.setPadding(0, dp(4), 0, dp(2));
                    String[] shapes = new String[]{"Auto", "Box", "Sphere", "Capsule"};
                    for (int si = 0; si < shapes.length; si++) {
                        final String sh = shapes[si];
                        TextView sChip = makeMiniChip(sh, v -> {
                            NativeBridge.execJson("{\"cmd\":\"set_physics\",\"shape\":\"" + sh + "\"}");
                            refreshSceneUi();
                        });
                        if (sh.equalsIgnoreCase(pShape)) sChip.setTextColor(cAccent());
                        phShapeRow.addView(sChip);
                        if (si < shapes.length - 1) phShapeRow.addView(makeSpacer(dp(3)));
                    }
                    inspectorContainer.addView(phShapeRow);

                    if ("Active".equalsIgnoreCase(pType)) {
                        inspectorContainer.addView(makePropStepper("Mass", pMass, 0.50f, val -> {
                            float m = Math.max(0.1f, val);
                            NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"set_physics\",\"mass\":%.2f}", m));
                            refreshSceneUi();
                        }));
                    }
                    inspectorContainer.addView(makePropStepper("Bnc", pBounce, 0.10f, val -> {
                        float b = Math.max(0f, Math.min(1f, val));
                        NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"set_physics\",\"bounciness\":%.2f}", b));
                        refreshSceneUi();
                    }));
                    inspectorContainer.addView(makePropStepper("Fric", pFric, 0.10f, val -> {
                        float f = Math.max(0f, Math.min(1f, val));
                        NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"set_physics\",\"friction\":%.2f}", f));
                        refreshSceneUi();
                    }));
                }

                LinearLayout phWorldRow = new LinearLayout(this);
                phWorldRow.setOrientation(LinearLayout.HORIZONTAL);
                phWorldRow.setPadding(0, dp(4), 0, 0);
                TextView floorChip = makeMiniChip(physFloor ? "Floor:ON" : "Floor:OFF", v -> {
                    NativeBridge.execJson("{\"cmd\":\"set_physics\",\"floor_enabled\":" + (!physFloor) + "}");
                    refreshSceneUi();
                });
                if (physFloor) floorChip.setTextColor(cAccent());
                phWorldRow.addView(floorChip);
                phWorldRow.addView(makeSpacer(dp(3)));
                String gravLbl = String.format(Locale.US, "G:%.1f", physGrav);
                phWorldRow.addView(makeMiniChip(gravLbl, v -> {
                    double nextG = (physGrav < -5.0) ? -1.62 : (physGrav < -0.5 ? 0.0 : (physGrav < 1.0 ? 9.81 : -9.81));
                    NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"set_physics\",\"gravity\":%.2f}", nextG));
                    refreshSceneUi();
                    showStudioToast(String.format(Locale.US, "Gravity: %.2f m/s²", nextG));
                }));
                phWorldRow.addView(makeSpacer(dp(3)));
                phWorldRow.addView(makeMiniChip("+Tower", v -> {
                    NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"demo_tower\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                    showStudioToast("Tower Smash Physics Demo!");
                }));
                phWorldRow.addView(makeSpacer(dp(3)));
                phWorldRow.addView(makeMiniChip("+Bounce", v -> {
                    NativeBridge.execJson("{\"cmd\":\"physics_control\",\"action\":\"demo_bounce\"}");
                    glView.reloadMesh();
                    refreshSceneUi();
                    showStudioToast("Bouncy Balls Physics Demo!");
                }));
                inspectorContainer.addView(phWorldRow);
            }

            // v3.0.0 Procedural PBR Shader & Emission Inspector Section
            if (selectedObj != null) {
                String shName = root.optString("sel_shader", "Solid");
                double shScale = root.optDouble("sel_shader_scale", 4.0);
                boolean emOn = root.optBoolean("sel_emissive", false);

                TextView shHdr = new TextView(this);
                shHdr.setText("SHADER & EMISSION");
                shHdr.setTextSize(9.5f);
                shHdr.setTextColor(Color.parseColor("#888888"));
                shHdr.setPadding(0, dp(8), 0, dp(3));
                inspectorContainer.addView(shHdr);

                LinearLayout shRow = new LinearLayout(this);
                shRow.setOrientation(LinearLayout.HORIZONTAL);
                shRow.addView(makeMiniChip("Map: " + shName, v -> dispatchAndNotify("mat_shader_cycle")));
                shRow.addView(makeSpacer(dp(4)));
                shRow.addView(makeMiniChip("S-", v -> dispatchAndNotify("mat_scale_down")));
                shRow.addView(makeSpacer(dp(3)));
                shRow.addView(makeMiniChip(String.format(Locale.US, "%.0f", shScale), v -> dispatchAndNotify("mat_scale_up")));
                shRow.addView(makeSpacer(dp(4)));
                shRow.addView(makeMiniChip(emOn ? "Glow:ON" : "Glow", v -> dispatchAndNotify("mat_emission_toggle")));
                inspectorContainer.addView(shRow);

                // v3.0.0 Non-Destructive Modifier Stack Inspector Section
                TextView modHdr = new TextView(this);
                modHdr.setText("MODIFIER STACK (LIVE)");
                modHdr.setTextSize(9.5f);
                modHdr.setTextColor(Color.parseColor("#888888"));
                modHdr.setPadding(0, dp(8), 0, dp(3));
                inspectorContainer.addView(modHdr);

                LinearLayout modAddRow = new LinearLayout(this);
                modAddRow.setOrientation(LinearLayout.HORIZONTAL);
                modAddRow.addView(makeMiniChip("+Sub", v -> dispatchAndNotify("mod_stack_add_subsurf")));
                modAddRow.addView(makeSpacer(dp(3)));
                modAddRow.addView(makeMiniChip("+Mir", v -> dispatchAndNotify("mod_stack_add_mirror")));
                modAddRow.addView(makeSpacer(dp(3)));
                modAddRow.addView(makeMiniChip("+Sol", v -> dispatchAndNotify("mod_stack_add_solidify")));
                modAddRow.addView(makeSpacer(dp(3)));
                modAddRow.addView(makeMiniChip("+Arr", v -> dispatchAndNotify("mod_stack_add_array")));
                modAddRow.addView(makeSpacer(dp(3)));
                modAddRow.addView(makeMiniChip("+Bev", v -> dispatchAndNotify("mod_stack_add_bevel")));
                inspectorContainer.addView(modAddRow);

                JSONArray modsArr = root.optJSONArray("sel_modifiers");
                if (modsArr != null) {
                    for (int mi = 0; mi < modsArr.length(); mi++) {
                        JSONObject mo = modsArr.getJSONObject(mi);
                        final int idx = mi;
                        String mName = mo.optString("name", "Mod");
                        boolean mOn = mo.optBoolean("enabled", true);
                        LinearLayout mRow = new LinearLayout(this);
                        mRow.setOrientation(LinearLayout.HORIZONTAL);
                        mRow.setGravity(Gravity.CENTER_VERTICAL);
                        mRow.setPadding(0, dp(3), 0, dp(2));
                        TextView mLbl = new TextView(this);
                        mLbl.setText((mOn ? "● " : "○ ") + mName);
                        mLbl.setTextSize(10.5f);
                        mLbl.setTextColor(mOn ? Color.WHITE : 0xFF777B84);
                        mRow.addView(mLbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                        mRow.addView(makeMiniChip(mOn ? "On" : "Off", v -> dispatchAndNotify("mod_stack_toggle:" + idx)));
                        mRow.addView(makeSpacer(dp(3)));
                        mRow.addView(makeMiniChip("↑", v -> dispatchAndNotify("mod_stack_up:" + idx)));
                        mRow.addView(makeSpacer(dp(3)));
                        mRow.addView(makeMiniChip("✓", v -> dispatchAndNotify("mod_stack_apply:" + idx)));
                        mRow.addView(makeSpacer(dp(3)));
                        mRow.addView(makeMiniChip("✕", v -> dispatchAndNotify("mod_stack_remove:" + idx)));
                        inspectorContainer.addView(mRow);
                    }
                }

                // v3.0.0 Shape Keys (Morph Targets) Inspector Section
                TextView skHdr = new TextView(this);
                skHdr.setText("SHAPE KEYS (MORPH)");
                skHdr.setTextSize(9.5f);
                skHdr.setTextColor(Color.parseColor("#888888"));
                skHdr.setPadding(0, dp(8), 0, dp(3));
                inspectorContainer.addView(skHdr);

                LinearLayout skAddRow = new LinearLayout(this);
                skAddRow.setOrientation(LinearLayout.HORIZONTAL);
                skAddRow.addView(makeMiniChip("+Inflate", v -> dispatchAndNotify("shapekey_add_inflate")));
                skAddRow.addView(makeSpacer(dp(4)));
                skAddRow.addView(makeMiniChip("+Twist", v -> dispatchAndNotify("shapekey_add_twist")));
                skAddRow.addView(makeSpacer(dp(4)));
                skAddRow.addView(makeMiniChip("+Taper", v -> dispatchAndNotify("shapekey_add_taper")));
                inspectorContainer.addView(skAddRow);

                JSONArray skArr = root.optJSONArray("sel_shapekeys");
                if (skArr != null) {
                    for (int si = 0; si < skArr.length(); si++) {
                        JSONObject so = skArr.getJSONObject(si);
                        final int sIdx = si;
                        String sName = so.optString("name", "Key");
                        final float sw = (float) so.optDouble("weight", 0.0);
                        LinearLayout sRow = new LinearLayout(this);
                        sRow.setOrientation(LinearLayout.HORIZONTAL);
                        sRow.setGravity(Gravity.CENTER_VERTICAL);
                        sRow.setPadding(0, dp(3), 0, dp(2));
                        TextView sLbl = new TextView(this);
                        sLbl.setText(sName + " " + String.format(Locale.US, "%.1f", sw));
                        sLbl.setTextSize(10.5f);
                        sLbl.setTextColor(Color.WHITE);
                        sRow.addView(sLbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
                        sRow.addView(makeMiniChip("-", v -> dispatchAndNotify("shapekey_weight:" + sIdx + ":" + clamp01(sw - 0.2f))));
                        sRow.addView(makeSpacer(dp(3)));
                        sRow.addView(makeMiniChip("+", v -> dispatchAndNotify("shapekey_weight:" + sIdx + ":" + clamp01(sw + 0.2f))));
                        sRow.addView(makeSpacer(dp(3)));
                        sRow.addView(makeMiniChip("✕", v -> dispatchAndNotify("shapekey_remove:" + sIdx)));
                        inspectorContainer.addView(sRow);
                    }
                }
            }
        } catch (Exception ignored) {}
    }

    private interface FloatConsumer { void accept(float v); }

    private LinearLayout makePropStepper(String label, float current, float step, FloatConsumer onChange) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(2), dp(2), dp(2), dp(2));

        TextView tvLbl = new TextView(this);
        tvLbl.setText(label);
        tvLbl.setTextSize(10.5f);
        tvLbl.setTypeface(Typeface.MONOSPACE);
        tvLbl.setTextColor(Color.parseColor("#B0B0B0"));
        row.addView(tvLbl, new LinearLayout.LayoutParams(dp(30), ViewGroup.LayoutParams.WRAP_CONTENT));

        row.addView(makeWinIconCtrl("minus", v -> onChange.accept(current - step)));

        TextView valTv = new TextView(this);
        valTv.setText(String.format(Locale.US, "%.2f", current));
        valTv.setTextSize(10.5f);
        valTv.setTypeface(Typeface.MONOSPACE);
        valTv.setTextColor(Color.WHITE);
        valTv.setGravity(Gravity.CENTER);
        valTv.setOnClickListener(v -> showCustomInputModal(label, String.format(Locale.US, "%.2f", current), true, "OK", str -> {
            try { onChange.accept(Float.parseFloat(str)); } catch (Exception ignored) {}
        }));
        row.addView(valTv, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        row.addView(makeWinIconCtrl("plus", v -> onChange.accept(current + step)));

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(3);
        row.setLayoutParams(lp);
        return row;
    }

    private void showRenameModal(long id, String currentName) {
        showCustomInputModal("Rename Object", currentName, false, "Rename", name -> {
            if (!name.isEmpty()) {
                NativeBridge.renameObject(id, name);
                refreshSceneUi();
                showStudioToast("Renamed -> " + name);
            }
        });
    }

    private void applyTransform(long id, float px, float py, float pz, float rx, float ry, float rz, float sx, float sy, float sz) {
        NativeBridge.setTransform(id, px, py, pz, rx, ry, rz, sx, sy, sz);
        glView.reloadMesh();
        refreshSceneUi();
    }

    private void applyMaterial(long id, float r, float g, float b, float met, float rough) {
        NativeBridge.setMaterial(id, r, g, b, met, rough);
        glView.reloadMesh();
        refreshSceneUi();
    }

    private float clamp01(float v) { return Math.max(0f, Math.min(1f, v)); }

    private TextView makeMiniChip(String text, View.OnClickListener click) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(10.5f);
        tv.setTextColor(Color.WHITE);
        tv.setPadding(dp(7), dp(3), dp(7), dp(3));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#343434"));
        bg.setCornerRadius(dp(6));
        bg.setStroke(dp(1), Color.parseColor("#5A5A5A"));
        tv.setBackground(bg);
        tv.setOnClickListener(click);
        return tv;
    }

    // ==================== MAIN MENU ====================

    private View makeLauncherVectorIcon(final String kind, final int color, final int sizeDp) {
        View v = new View(this) {
            @Override
            protected void onDraw(Canvas c) {
                super.onDraw(c);
                float w = getWidth(), h = getHeight();
                float cx = w * 0.5f, cy = h * 0.5f;
                float r = Math.min(w, h) * 0.42f;
                Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
                p.setColor(color);
                p.setStyle(Paint.Style.STROKE);
                p.setStrokeWidth(Math.max(1.5f, (dp(1) * 1.7f)));
                p.setStrokeCap(Paint.Cap.ROUND);
                p.setStrokeJoin(Paint.Join.ROUND);

                if ("plus".equals(kind)) {
                    p.setStrokeWidth(Math.max(2f, (dp(1) * 2.2f)));
                    c.drawLine(cx - r * 0.72f, cy, cx + r * 0.72f, cy, p);
                    c.drawLine(cx, cy - r * 0.72f, cx, cy + r * 0.72f, p);
                } else if ("chevron".equals(kind)) {
                    p.setStrokeWidth(Math.max(1.5f, (dp(1) * 1.8f)));
                    android.graphics.Path path = new android.graphics.Path();
                    path.moveTo(cx - r * 0.28f, cy - r * 0.55f);
                    path.lineTo(cx + r * 0.30f, cy);
                    path.lineTo(cx - r * 0.28f, cy + r * 0.55f);
                    c.drawPath(path, p);
                } else if ("cube".equals(kind)) {
                    float dx = r * 0.86f, dy = r * 0.48f;
                    android.graphics.Path hex = new android.graphics.Path();
                    hex.moveTo(cx, cy - r);
                    hex.lineTo(cx + dx, cy - dy);
                    hex.lineTo(cx + dx, cy + dy);
                    hex.lineTo(cx, cy + r);
                    hex.lineTo(cx - dx, cy + dy);
                    hex.lineTo(cx - dx, cy - dy);
                    hex.close();
                    c.drawPath(hex, p);
                    c.drawLine(cx, cy, cx, cy + r, p);
                    c.drawLine(cx, cy, cx + dx, cy - dy, p);
                    c.drawLine(cx, cy, cx - dx, cy - dy, p);
                } else if ("gear".equals(kind)) {
                    c.drawCircle(cx, cy, r * 0.34f, p);
                    c.drawCircle(cx, cy, r * 0.68f, p);
                    for (int i = 0; i < 8; i++) {
                        double a = i * Math.PI / 4.0;
                        float x0 = cx + (float) Math.cos(a) * r * 0.68f;
                        float y0 = cy + (float) Math.sin(a) * r * 0.68f;
                        float x1 = cx + (float) Math.cos(a) * r * 0.96f;
                        float y1 = cy + (float) Math.sin(a) * r * 0.96f;
                        c.drawLine(x0, y0, x1, y1, p);
                    }
                } else if ("folder".equals(kind)) {
                    android.graphics.Path fp = new android.graphics.Path();
                    fp.moveTo(cx - r * 0.92f, cy - r * 0.58f);
                    fp.lineTo(cx - r * 0.22f, cy - r * 0.58f);
                    fp.lineTo(cx, cy - r * 0.34f);
                    fp.lineTo(cx + r * 0.92f, cy - r * 0.34f);
                    fp.lineTo(cx + r * 0.92f, cy + r * 0.66f);
                    fp.lineTo(cx - r * 0.92f, cy + r * 0.66f);
                    fp.close();
                    c.drawPath(fp, p);
                } else if ("search".equals(kind)) {
                    float cr = r * 0.58f;
                    c.drawCircle(cx - r * 0.14f, cy - r * 0.14f, cr, p);
                    c.drawLine(cx + r * 0.28f, cy + r * 0.28f, cx + r * 0.85f, cy + r * 0.85f, p);
                } else if ("list".equals(kind)) {
                    float[] ys = { cy - r * 0.52f, cy, cy + r * 0.52f };
                    for (float y : ys) {
                        c.drawLine(cx - r * 0.78f, y, cx - r * 0.62f, y, p);
                        c.drawLine(cx - r * 0.28f, y, cx + r * 0.78f, y, p);
                    }
                } else if ("grid".equals(kind)) {
                    float g = r * 0.16f, s = r * 0.62f;
                    c.drawRect(cx - g - s, cy - g - s, cx - g, cy - g, p);
                    c.drawRect(cx + g, cy - g - s, cx + g + s, cy - g, p);
                    c.drawRect(cx - g - s, cy + g, cx - g, cy + g + s, p);
                    c.drawRect(cx + g, cy + g, cx + g + s, cy + g + s, p);
                } else if ("dots".equals(kind)) {
                    p.setStyle(Paint.Style.FILL);
                    float dr = Math.max(1.6f, (dp(1) * 1.5f));
                    c.drawCircle(cx, cy - r * 0.58f, dr, p);
                    c.drawCircle(cx, cy, dr, p);
                    c.drawCircle(cx, cy + r * 0.58f, dr, p);
                } else if ("db".equals(kind)) {
                    p.setStrokeWidth(Math.max(1.2f, (dp(1) * 1.2f)));
                    c.drawOval(cx - r * 0.72f, cy - r * 0.78f, cx + r * 0.72f, cy - r * 0.22f, p);
                    c.drawLine(cx - r * 0.72f, cy - r * 0.50f, cx - r * 0.72f, cy + r * 0.52f, p);
                    c.drawLine(cx + r * 0.72f, cy - r * 0.50f, cx + r * 0.72f, cy + r * 0.52f, p);
                    c.drawArc(cx - r * 0.72f, cy - r * 0.25f, cx + r * 0.72f, cy + r * 0.25f, 0, 180, false, p);
                    c.drawArc(cx - r * 0.72f, cy + r * 0.24f, cx + r * 0.72f, cy + r * 0.78f, 0, 180, false, p);
                } else if ("cal".equals(kind)) {
                    p.setStrokeWidth(Math.max(1.2f, (dp(1) * 1.2f)));
                    c.drawRoundRect(cx - r * 0.75f, cy - r * 0.56f, cx + r * 0.75f, cy + r * 0.76f, dp(2), dp(2), p);
                    c.drawLine(cx - r * 0.75f, cy - r * 0.14f, cx + r * 0.75f, cy - r * 0.14f, p);
                    c.drawLine(cx - r * 0.34f, cy - r * 0.80f, cx - r * 0.34f, cy - r * 0.42f, p);
                    c.drawLine(cx + r * 0.34f, cy - r * 0.80f, cx + r * 0.34f, cy - r * 0.42f, p);
                } else if ("play".equals(kind)) {
                    p.setStyle(Paint.Style.FILL);
                    android.graphics.Path tri = new android.graphics.Path();
                    tri.moveTo(cx - r * 0.45f, cy - r * 0.62f);
                    tri.lineTo(cx + r * 0.68f, cy);
                    tri.lineTo(cx - r * 0.45f, cy + r * 0.62f);
                    tri.close();
                    c.drawPath(tri, p);
                }
            }
        };
        v.setLayoutParams(new LinearLayout.LayoutParams(dp(sizeDp), dp(sizeDp)));
        return v;
    }

    private LinearLayout makeLauncherActionPill(String iconKind, String label, Runnable onClick) {
        LinearLayout pill = new LinearLayout(this);
        pill.setOrientation(LinearLayout.HORIZONTAL);
        pill.setGravity(Gravity.CENTER_VERTICAL);
        pill.setPadding(dp(12), dp(10), dp(14), dp(10));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#141417"));
        bg.setCornerRadius(dp(16));
        bg.setStroke(dp(1), Color.parseColor("#26262C"));
        pill.setBackground(bg);

        FrameLayout badge = new FrameLayout(this);
        GradientDrawable bBg = new GradientDrawable();
        bBg.setShape(GradientDrawable.OVAL);
        bBg.setColor(Color.parseColor("#202025"));
        badge.setBackground(bBg);
        View ico = makeLauncherVectorIcon(iconKind, Color.parseColor("#EAEAEF"), 16);
        FrameLayout.LayoutParams ilp = new FrameLayout.LayoutParams(dp(16), dp(16), Gravity.CENTER);
        badge.addView(ico, ilp);
        pill.addView(badge, new LinearLayout.LayoutParams(dp(30), dp(30)));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(14f);
        tv.setTextColor(Color.parseColor("#F0F0F4"));
        tv.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        pill.addView(tv, tlp);

        pill.addView(makeLauncherVectorIcon("chevron", Color.parseColor("#8A8A94"), 15));
        pill.setOnClickListener(v -> onClick.run());

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(50));
        lp.bottomMargin = dp(12);
        pill.setLayoutParams(lp);
        return pill;
    }

    private LinearLayout buildSplitMainMenu() {
        LinearLayout split = new LinearLayout(this);
        split.setOrientation(LinearLayout.HORIZONTAL);
        split.setBackgroundColor(Color.parseColor("#0A0A0C"));
        split.setClickable(true);

        FrameLayout leftWrap = new FrameLayout(this);
        View watermark = new View(this) {
            @Override
            protected void onDraw(Canvas c) {
                super.onDraw(c);
                float w = getWidth(), h = getHeight();
                Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
                p.setStyle(Paint.Style.FILL);

                float s = Math.min(w, h) * 0.44f;
                float cx = w * 0.24f;
                float cy = h * 0.90f;
                p.setColor(Color.parseColor("#141418"));
                android.graphics.Path topFace = new android.graphics.Path();
                topFace.moveTo(cx, cy - s * 0.92f);
                topFace.lineTo(cx + s * 0.85f, cy - s * 0.44f);
                topFace.lineTo(cx, cy + s * 0.04f);
                topFace.lineTo(cx - s * 0.85f, cy - s * 0.44f);
                topFace.close();
                c.drawPath(topFace, p);

                p.setColor(Color.parseColor("#18181D"));
                android.graphics.Path rightFace = new android.graphics.Path();
                rightFace.moveTo(cx + s * 0.06f, cy + s * 0.10f);
                rightFace.lineTo(cx + s * 0.88f, cy - s * 0.36f);
                rightFace.lineTo(cx + s * 0.88f, cy + s * 0.56f);
                rightFace.lineTo(cx + s * 0.06f, cy + s * 1.02f);
                rightFace.close();
                c.drawPath(rightFace, p);

                float sx = cx + s * 0.96f;
                float sy = cy - s * 0.66f;
                float sr = dp(16);
                p.setColor(Color.parseColor("#1C1C22"));
                android.graphics.Path star = new android.graphics.Path();
                star.moveTo(sx, sy - sr);
                star.quadTo(sx, sy, sx + sr, sy);
                star.quadTo(sx, sy, sx, sy + sr);
                star.quadTo(sx, sy, sx - sr, sy);
                star.quadTo(sx, sy, sx, sy - sr);
                star.close();
                c.drawPath(star, p);
            }
        };
        leftWrap.addView(watermark, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        LinearLayout left = new LinearLayout(this);
        left.setOrientation(LinearLayout.VERTICAL);
        left.setPadding(dp(18), dp(20), dp(18), dp(20));

        LinearLayout newProjBtn = new LinearLayout(this);
        newProjBtn.setOrientation(LinearLayout.HORIZONTAL);
        newProjBtn.setGravity(Gravity.CENTER_VERTICAL);
        newProjBtn.setPadding(dp(18), dp(12), dp(16), dp(12));
        GradientDrawable whitePill = new GradientDrawable();
        whitePill.setColor(Color.parseColor("#F4F4F6"));
        whitePill.setCornerRadius(dp(16));
        newProjBtn.setBackground(whitePill);

        LinearLayout centerNew = new LinearLayout(this);
        centerNew.setOrientation(LinearLayout.HORIZONTAL);
        centerNew.setGravity(Gravity.CENTER);
        centerNew.addView(makeLauncherVectorIcon("plus", Color.parseColor("#0D0D0F"), 18));
        TextView newLbl = new TextView(this);
        newLbl.setText("  New Project");
        newLbl.setTextSize(15f);
        newLbl.setTypeface(Typeface.DEFAULT_BOLD);
        newLbl.setTextColor(Color.parseColor("#0D0D0F"));
        centerNew.addView(newLbl);
        newProjBtn.addView(centerNew, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        newProjBtn.addView(makeLauncherVectorIcon("chevron", Color.parseColor("#0D0D0F"), 16));
        newProjBtn.setOnClickListener(v -> createInstantDefaultCubeProject());

        LinearLayout.LayoutParams nLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(54));
        nLp.bottomMargin = dp(14);
        left.addView(newProjBtn, nLp);

        left.addView(makeLauncherActionPill("cube", "Import 3D", this::launchModelPicker));
        left.addView(makeLauncherActionPill("gear", "Settings", this::showSettingsModal));
        resumeBtn = makeLauncherActionPill("play", "Resume", this::showEditor);
        resumeBtn.setVisibility(View.GONE);
        left.addView(resumeBtn);

        leftWrap.addView(left, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        split.addView(leftWrap, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 0.295f));

        View vLine = new View(this);
        vLine.setBackgroundColor(Color.parseColor("#202026"));
        split.addView(vLine, new LinearLayout.LayoutParams(dp(1), ViewGroup.LayoutParams.MATCH_PARENT));

        LinearLayout rightCol = new LinearLayout(this);
        rightCol.setOrientation(LinearLayout.VERTICAL);
        rightCol.setPadding(dp(22), dp(18), dp(22), dp(12));

        LinearLayout headerRow = new LinearLayout(this);
        headerRow.setOrientation(LinearLayout.HORIZONTAL);
        headerRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams hrLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        hrLp.bottomMargin = dp(16);

        headerRow.addView(makeLauncherVectorIcon("cube", Color.parseColor("#F2F2F6"), 22));

        TextView projTitle = new TextView(this);
        projTitle.setText("  Projects ");
        projTitle.setTextSize(19f);
        projTitle.setTypeface(Typeface.DEFAULT_BOLD);
        projTitle.setTextColor(Color.parseColor("#F5F5F8"));
        headerRow.addView(projTitle);

        projectsCountLabel = new TextView(this);
        projectsCountLabel.setText("(0)");
        projectsCountLabel.setTextSize(17f);
        projectsCountLabel.setTextColor(Color.parseColor("#7D7D88"));
        headerRow.addView(projectsCountLabel);

        View spacer = new View(this);
        headerRow.addView(spacer, new LinearLayout.LayoutParams(0, 1, 1f));

        LinearLayout searchPill = new LinearLayout(this);
        searchPill.setOrientation(LinearLayout.HORIZONTAL);
        searchPill.setGravity(Gravity.CENTER_VERTICAL);
        searchPill.setPadding(dp(12), 0, dp(12), 0);
        GradientDrawable sBg = new GradientDrawable();
        sBg.setColor(Color.parseColor("#141417"));
        sBg.setCornerRadius(dp(13));
        sBg.setStroke(dp(1), Color.parseColor("#28282F"));
        searchPill.setBackground(sBg);

        searchPill.addView(makeLauncherVectorIcon("search", Color.parseColor("#888892"), 15));
        EditText searchInput = new EditText(this);
        searchInput.setHint("Search projects...");
        searchInput.setHintTextColor(Color.parseColor("#70707A"));
        searchInput.setTextColor(Color.parseColor("#F0F0F4"));
        searchInput.setTextSize(13f);
        searchInput.setSingleLine(true);
        searchInput.setBackground(null);
        searchInput.setPadding(dp(8), 0, dp(4), 0);
        searchInput.addTextChangedListener(new android.text.TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {
                projectSearchQuery = s != null ? s.toString().trim().toLowerCase(Locale.US) : "";
                refreshProjectList();
            }
            @Override public void afterTextChanged(android.text.Editable e) {}
        });
        searchPill.addView(searchInput, new LinearLayout.LayoutParams(dp(168), ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams spLp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(38));
        spLp.rightMargin = dp(10);
        headerRow.addView(searchPill, spLp);

        final FrameLayout viewToggle = new FrameLayout(this);
        GradientDrawable vtBg = new GradientDrawable();
        vtBg.setColor(Color.parseColor("#141417"));
        vtBg.setCornerRadius(dp(11));
        vtBg.setStroke(dp(1), Color.parseColor("#28282F"));
        viewToggle.setBackground(vtBg);
        viewToggle.addView(makeLauncherVectorIcon("list", Color.parseColor("#E8E8EE"), 18),
            new FrameLayout.LayoutParams(dp(18), dp(18), Gravity.CENTER));
        viewToggle.setOnClickListener(v -> {
            projectGridMode = !projectGridMode;
            viewToggle.removeAllViews();
            viewToggle.addView(
                makeLauncherVectorIcon(projectGridMode ? "grid" : "list", Color.parseColor("#E8E8EE"), 18),
                new FrameLayout.LayoutParams(dp(18), dp(18), Gravity.CENTER));
            refreshProjectList();
        });
        headerRow.addView(viewToggle, new LinearLayout.LayoutParams(dp(38), dp(38)));
        rightCol.addView(headerRow, hrLp);

        ScrollView rightScroll = new ScrollView(this);
        rightScroll.setVerticalScrollBarEnabled(false);
        projectGridContainer = new LinearLayout(this);
        projectGridContainer.setOrientation(LinearLayout.VERTICAL);
        projectGridContainer.setPadding(0, dp(2), 0, dp(20));
        rightScroll.addView(projectGridContainer);
        rightCol.addView(rightScroll, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        split.addView(rightCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 0.705f));
        return split;
    }

    private void createInstantDefaultCubeProject() {
        activeProjectName = "Scene_" + (getProjectFiles().length + 1);
        NativeBridge.dispatchAction("new_default_cube");
        activeMode = "mode_object";
        timelineOpen = false;
        timelinePanel.setVisibility(View.GONE);
        setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", false);
        hasActiveSession = true;
        updateModeTabLabel();
        glView.reloadMesh();
        rebuildBottomDock();
        refreshSceneUi();
        saveCurrentProjectSilently();
        showEditor();
    }

    // ==================== CUSTOM TOP BAR MENUS ====================

    private void showFileMenu(View anchor) {
        showCustomMenu(anchor, "File", new MenuEntry[]{
            new MenuEntry("menu", "Projects", "", () -> { saveCurrentProjectSilently(); showMainMenu(); }),
            new MenuEntry("add_cube", "New", "", this::createInstantDefaultCubeProject),
            new MenuEntry("export_obj", "Save Project", ".fmproj", () -> saveExport("save_project", activeProjectName + ".fmproj")),
            new MenuEntry("export_obj", "Export OBJ", ".obj", () -> saveExport("export_obj", activeProjectName + ".obj")),
            new MenuEntry("open", "Import 3D", "obj/glb/fbx+", this::launchModelPicker),
            new MenuEntry("settings", "Settings", "", this::showSettingsModal),
            new MenuEntry("graph", "MCP Tunnel", "remote", this::showMcpTunnelModal),
            new MenuEntry("export_glb", "Export glTF", ".glb", () -> saveExport("export_glb", activeProjectName + ".glb")),
            new MenuEntry("export_fbx", "Export FBX", ".fbx", () -> saveExport("export_fbx", activeProjectName + ".fbx")),
            new MenuEntry("export_usda", "Export USD", ".usda", () -> saveExport("export_usda", activeProjectName + ".usda")),
            new MenuEntry("export_stl", "Export STL", ".stl", () -> saveExport("export_stl", activeProjectName + ".stl")),
            new MenuEntry("render_quad", "4-View", ".png", () -> saveExport("render_quad", activeProjectName + "_4view.png")),
        });
    }

    private void showEditMenu(View anchor) {
        showCustomMenu(anchor, "Edit", new MenuEntry[]{
            new MenuEntry("undo", "Undo", "Ctrl+Z", () -> dispatchAndNotify("undo")),
            new MenuEntry("redo", "Redo", "Ctrl+Y", () -> dispatchAndNotify("redo")),
            new MenuEntry("toggle_shade", "Shade Smooth", "", () -> dispatchAndNotify("shade_smooth")),
            new MenuEntry("add_cube", "Shade Flat", "", () -> dispatchAndNotify("shade_flat")),
            new MenuEntry("duplicate", "Duplicate", "Shift+D", () -> dispatchAndNotify("duplicate")),
            new MenuEntry("join_all", "Join All", "Ctrl+J", () -> dispatchAndNotify("join_all")),
            new MenuEntry("move", "Origin to Geometry", "", () -> dispatchAndNotify("center_origin")),
            new MenuEntry("extrude", "Drop to Floor", "", () -> dispatchAndNotify("drop_to_floor")),
            new MenuEntry("delete_obj", "Delete Selected", "X", () -> dispatchAndNotify("delete_obj")),
        });
    }

    private void showAddMenu(View anchor) {
        showCustomMenu(anchor, "Add Mesh", new MenuEntry[]{
            new MenuEntry("sub_face", "Plane", "4v 1f", () -> dispatchAndNotify("add_plane")),
            new MenuEntry("add_cube", "Cube", "8v 6f", () -> dispatchAndNotify("add_cube")),
            new MenuEntry("mode_sculpt", "Circle", "32v", () -> dispatchAndNotify("add_circle")),
            new MenuEntry("mode_sculpt", "UV Sphere", "482v 512f", () -> dispatchAndNotify("add_uv_sphere")),
            new MenuEntry("triangulate", "Icosphere", "42v 80f", () -> dispatchAndNotify("add_icosphere")),
            new MenuEntry("cad_tube", "Cylinder", "32v 32f", () -> dispatchAndNotify("add_cylinder")),
            new MenuEntry("deform_taper", "Cone", "32v 32f", () -> dispatchAndNotify("add_cone")),
            new MenuEntry("mode_cad", "Torus", "1152v 576f", () -> dispatchAndNotify("add_torus")),
            new MenuEntry("wireframe", "Grid", "100v 81f", () -> dispatchAndNotify("add_grid")),
            new MenuEntry("mode_sculpt", "Monkey (Suzanne)", "507v 500f", () -> dispatchAndNotify("add_monkey")),
            new MenuEntry("stud_brick", "Stud Brick 2x4", "Voxel", () -> dispatchAndNotify("stud_brick")),
            new MenuEntry("cad_gear", "CAD Spur Gear", "CAD", () -> dispatchAndNotify("cad_gear")),
            new MenuEntry("cad_tube", "CAD Hollow Tube", "CAD", () -> dispatchAndNotify("cad_tube")),
            new MenuEntry("bone_add", "Armature Bone", "Rig", () -> {
                switchMode("mode_rig");
                dispatchAndNotify("bone_add");
            }),
            new MenuEntry("bone_humanoid", "Humanoid Rig", "11 Bones", () -> {
                switchMode("mode_rig");
                dispatchAndNotify("bone_humanoid");
            }),
            new MenuEntry("anim_cam_track", "Camera", "POV Object", () -> dispatchAndNotify("add_camera")),
            new MenuEntry("light_sun", "Sun Light", "Movable", () -> dispatchAndNotify("add_light_sun")),
            new MenuEntry("light_sun", "Point Light", "Movable", () -> dispatchAndNotify("add_light_point")),
            new MenuEntry("light_sun", "Spot Light", "Movable", () -> dispatchAndNotify("add_light_spot")),
            new MenuEntry("light_sun", "Area Light", "Movable", () -> dispatchAndNotify("add_light_area")),
            new MenuEntry("explorer", "Group", "Folder Node", () -> createEmptyGroupNode()),
            new MenuEntry("light_sun", "ParticleEmitter", "VFX Node", () -> addVfxNodeAndSelect("default")),
        });
    }

    private LinearLayout buildKnifeHudPill() {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(6), dp(4), dp(6), dp(4));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cSurface(0xEE));
        bg.setCornerRadius(dp(16));
        bg.setStroke(dp(1), cBorder());
        row.setBackground(bg);
        row.setElevation(dp(10));

        kfBtnNew = makeKnifeChip("New", () -> dispatchAndNotify("knife_new"));
        kfBtnMid = makeKnifeChip("Mid", () -> dispatchAndNotify("knife_mid"));
        kfBtnThru = makeKnifeChip("Thru", () -> dispatchAndNotify("knife_thru"));
        kfBtnX = makeKnifeChip("X", () -> dispatchAndNotify("knife_axis_x"));
        kfBtnY = makeKnifeChip("Y", () -> dispatchAndNotify("knife_axis_y"));
        kfBtnZ = makeKnifeChip("Z", () -> dispatchAndNotify("knife_axis_z"));
        kfBtnAngle = makeKnifeChip("30°", () -> dispatchAndNotify("knife_angle"));
        kfBtnCancel = makeKnifeChip("✕", () -> dispatchAndNotify("knife_cancel"));

        for (TextView tv : new TextView[]{kfBtnNew, kfBtnMid, kfBtnThru, kfBtnX, kfBtnY, kfBtnZ, kfBtnAngle, kfBtnCancel}) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.setMargins(dp(2), 0, dp(2), 0);
            row.addView(tv, lp);
        }
        return row;
    }

    private TextView makeKnifeChip(String text, Runnable onClick) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(11f);
        tv.setTypeface(Typeface.DEFAULT_BOLD);
        tv.setTextColor(0xFFDCE2EC);
        tv.setGravity(Gravity.CENTER);
        tv.setMinWidth(dp(34));
        tv.setPadding(dp(9), dp(5), dp(9), dp(5));
        tv.setOnClickListener(v -> onClick.run());
        return tv;
    }

    private void styleKnifeChip(TextView tv, boolean active, int activeBg, int activeFg, int idleFg) {
        if (tv == null) return;
        if (active) {
            GradientDrawable pill = new GradientDrawable();
            pill.setColor(activeBg);
            pill.setCornerRadius(dp(10));
            tv.setBackground(pill);
            tv.setTextColor(activeFg);
        } else {
            tv.setBackground(null);
            tv.setTextColor(idleFg);
        }
    }

    private void updateKnifeHudUi(boolean active, boolean mid, boolean thru, int axis, boolean angle) {
        if (knifeHudPill == null) return;
        knifeHudPill.setVisibility(active ? View.VISIBLE : View.GONE);
        if (!active) return;
        knifeHudPill.bringToFront();
        styleKnifeChip(kfBtnNew, false, 0, 0xFFFFFFFF, 0xFFDCE2EC);
        styleKnifeChip(kfBtnMid, mid, 0xFFE6B82E, 0xFF121418, 0xFFDCE2EC);
        styleKnifeChip(kfBtnThru, thru, 0xFF0EA5E9, 0xFFFFFFFF, 0xFF7DD3FC);
        styleKnifeChip(kfBtnX, axis == 0, 0xFFE5484D, 0xFFFFFFFF, 0xFFF28B82);
        styleKnifeChip(kfBtnY, axis == 1, 0xFF30A46C, 0xFFFFFFFF, 0xFF81C995);
        styleKnifeChip(kfBtnZ, axis == 2, 0xFF3B82F6, 0xFFFFFFFF, 0xFF8AB4F8);
        styleKnifeChip(kfBtnAngle, angle, 0xFFEAF0FA, 0xFF121418, 0xFFDCE2EC);
        styleKnifeChip(kfBtnCancel, false, 0, 0xFFFFFFFF, 0xFFE07878);
    }

    private LinearLayout buildUvCanvasPanel() {
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(cPanelBg(0xF2));
        bg.setCornerRadius(dp(12));
        bg.setStroke(dp(1), cBorder());
        panel.setBackground(bg);
        panel.setElevation(dp(10));

        // Header bar (draggable)
        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        hdr.setPadding(dp(10), dp(6), dp(8), dp(6));

        ImageView ico = new ImageView(this);
        ico.setImageDrawable(new OutlineIconDrawable(this, "mode_uv", true));
        hdr.addView(ico, new LinearLayout.LayoutParams(dp(15), dp(15)));

        TextView title = new TextView(this);
        title.setText("  UV Canvas [0..1]");
        title.setTextColor(0xFFF2F5FA);
        title.setTextSize(11f);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        hdr.addView(title, tLp);

        ImageView closeBtn = new ImageView(this);
        closeBtn.setImageDrawable(new OutlineIconDrawable(this, "close", false));
        closeBtn.setPadding(dp(4), dp(4), dp(4), dp(4));
        closeBtn.setOnClickListener(v -> panel.setVisibility(View.GONE));
        hdr.addView(closeBtn, new LinearLayout.LayoutParams(dp(22), dp(22)));

        // Drag header to reposition floating UV Canvas anywhere on screen
        final float[] dragOff = new float[2];
        hdr.setOnTouchListener((v, ev) -> {
            switch (ev.getActionMasked()) {
                case android.view.MotionEvent.ACTION_DOWN:
                    dragOff[0] = panel.getX() - ev.getRawX();
                    dragOff[1] = panel.getY() - ev.getRawY();
                    return true;
                case android.view.MotionEvent.ACTION_MOVE:
                    float nx = ev.getRawX() + dragOff[0];
                    float ny = ev.getRawY() + dragOff[1];
                    int pw = rootLayout.getWidth();
                    int ph = rootLayout.getHeight();
                    if (pw > panel.getWidth()) nx = Math.max(dp(6), Math.min(pw - panel.getWidth() - dp(6), nx));
                    if (ph > panel.getHeight()) ny = Math.max(dp(80), Math.min(ph - panel.getHeight() - dp(6), ny));
                    panel.setX(nx);
                    panel.setY(ny);
                    return true;
            }
            return false;
        });
        panel.addView(hdr, new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        uvEditorView = new UvEditorView(this);
        uvEditorView.setAccentColor(cAccent());
        uvEditorView.setOnUvChangedListener(() -> glView.reloadMesh());
        LinearLayout.LayoutParams cvLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        cvLp.setMargins(dp(6), 0, dp(6), dp(6));
        panel.addView(uvEditorView, cvLp);
        return panel;
    }

    private void showModifiersMenu(View anchor) {
        showCustomMenu(anchor, "Modifiers", new MenuEntry[]{
            new MenuEntry("subdivide", "Subdivision Surface", "Live", () -> dispatchAndNotify("mod_stack_add_subsurf")),
            new MenuEntry("extrude", "Solidify (Shell)", "Live", () -> dispatchAndNotify("mod_stack_add_solidify")),
            new MenuEntry("bevel", "Bevel Edges", "Live", () -> dispatchAndNotify("mod_stack_add_bevel")),
            new MenuEntry("mirror_x", "Mirror X", "Live", () -> dispatchAndNotify("mod_stack_add_mirror")),
            new MenuEntry("mirror_x", "Mirror Y", "Axis Y", () -> dispatchAndNotify("mod_mirror_y")),
            new MenuEntry("mirror_x", "Mirror Z", "Axis Z", () -> dispatchAndNotify("mod_mirror_z")),
            new MenuEntry("duplicate", "Linear Array", "Live 3x", () -> dispatchAndNotify("mod_stack_add_array")),
            new MenuEntry("rotate", "Radial Array", "6x", () -> dispatchAndNotify("mod_array_radial")),
            new MenuEntry("cad_union", "Boolean: Union", "CSG", () -> dispatchAndNotify("cad_union")),
            new MenuEntry("cad_subtract", "Boolean: Difference", "CSG", () -> dispatchAndNotify("cad_subtract")),
            new MenuEntry("cad_intersect", "Boolean: Intersect", "CSG", () -> dispatchAndNotify("cad_intersect")),
            new MenuEntry("retopo_decimate", "Decimate 50%", "Retopo", () -> dispatchAndNotify("retopo_decimate")),
            new MenuEntry("retopo_quad", "Tris -> Quads", "Retopo", () -> dispatchAndNotify("retopo_quad")),
            new MenuEntry("retopo_remesh", "Quad Remesh", "Retopo", () -> dispatchAndNotify("retopo_remesh")),
            new MenuEntry("retopo_relax", "Relax Edge Flow", "Retopo", () -> dispatchAndNotify("retopo_relax")),
            new MenuEntry("retopo_weld", "Weld Doubles", "Retopo", () -> dispatchAndNotify("retopo_weld")),
        });
    }

    private void showViewMenu(View anchor) {
        showCustomMenu(anchor, "View", new MenuEntry[]{
            new MenuEntry("add_cube", "Solid PBR", "", () -> { glView.setShadingMode(0); dispatchAndNotify("shade_mode_solid"); }),
            new MenuEntry("mode_sculpt", "MatCap", "", () -> { glView.setShadingMode(1); dispatchAndNotify("shade_mode_matcap"); }),
            new MenuEntry("wireframe", "Wireframe", "", () -> { glView.setShadingMode(2); dispatchAndNotify("shade_mode_wire"); }),
            new MenuEntry("select_all", "X-Ray", "", () -> { glView.setShadingMode(3); dispatchAndNotify("shade_mode_xray"); }),
            new MenuEntry("anim_cam_track", "Camera POV", "0", () -> dispatchAndNotify("cam_pov")),
            new MenuEntry("anim_cam_track", "Align Cam to View", "Ctrl+0", () -> dispatchAndNotify("cam_align_view")),
            new MenuEntry("anim_cam_track", "Cam Track", "", () -> dispatchAndNotify("anim_cam_track")),
            new MenuEntry("select", "Front", "", () -> dispatchAndNotify("cam_front")),
            new MenuEntry("select", "Right", "", () -> dispatchAndNotify("cam_right")),
            new MenuEntry("select", "Top", "", () -> dispatchAndNotify("cam_top")),
            new MenuEntry("rotate", "Reset Cam", "", () -> dispatchAndNotify("reset_camera")),
            new MenuEntry("mode_paint", "Material You", materialYouEnabled ? "ON" : "OFF", this::toggleMaterialYouTheme),
        });
    }

    private void showModeMenu(View anchor) {
        showCustomMenu(anchor, "Workspace Mode", new MenuEntry[]{
            new MenuEntry("add_cube", "Object Mode", "Tab", () -> switchMode("mode_object")),
            new MenuEntry("sub_face", "Edit Mode", "Vert/Edge/Face", () -> switchMode("mode_edit")),
            new MenuEntry("mode_animate", "Film Animator", "Timeline", () -> switchMode("mode_animate")),
            new MenuEntry("mode_sculpt", "Sculpt Mode", "Brushes", () -> switchMode("mode_sculpt")),
            new MenuEntry("mode_paint", "Vertex Paint", "Colors", () -> switchMode("mode_paint")),
            new MenuEntry("mode_voxel", "Voxel / Stud", "Blocks", () -> switchMode("mode_voxel")),
            new MenuEntry("mode_rig", "Rig / Pose", "Bones", () -> switchMode("mode_rig")),
            new MenuEntry("mode_uv", "UV / Retopo", "Unwrap/Quad", () -> switchMode("mode_uv")),
            new MenuEntry("mode_render", "Render / Export", "GLB/FBX/USD", () -> switchMode("mode_render")),
        });
    }

    private void switchMode(String modeId) {
        activeMode = modeId;
        String msg = NativeBridge.dispatchAction(activeMode);
        if (uvPanel != null) {
            if ("mode_uv".equals(modeId)) {
                uvPanel.setVisibility(View.VISIBLE);
                uvPanel.bringToFront();
                if (uvEditorView != null) uvEditorView.refreshUvData();
            } else {
                uvPanel.setVisibility(View.GONE);
            }
        }
        if ("mode_animate".equals(modeId)) {
            timelineOpen = true;
            if (!animWinInitialized) dockAnimatorWindow(false);
            timelinePanel.setVisibility(View.VISIBLE);
            timelinePanel.bringToFront();
            setTopTabHighlight(animTabIcon, animTabLabel, "mode_animate", true);
        }
        updateModeTabLabel();
        glView.reloadMesh();
        rebuildBottomDock();
        refreshSceneUi();
        showStudioToast(msg);
    }

    private void updateModeTabLabel() {
        if (modeTabLabel != null) {
            String raw = activeMode.replace("mode_", "");
            String cap = raw.isEmpty() ? "Object" : Character.toUpperCase(raw.charAt(0)) + raw.substring(1);
            modeTabLabel.setText(" " + cap + " ▾");
        }
        if (modeTabIcon != null) {
            String ik = "mode_object".equals(activeMode) ? "add_cube"
                : ("mode_edit".equals(activeMode) ? "sub_face" : activeMode);
            modeTabIcon.setImageDrawable(new OutlineIconDrawable(this, ik, true));
        }
        rebuildModeRibbon();
    }

    private TextView makeDesktopMenuItem(String label, View.OnClickListener listener) {
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(11.5f);
        tv.setTextColor(Color.parseColor("#DCE0E8"));
        tv.setGravity(Gravity.CENTER);
        tv.setPadding(dp(9), dp(4), dp(9), dp(4));
        tv.setSingleLine(true);
        tv.setOnClickListener(listener);
        return tv;
    }

    private View makeRibbonDivider() {
        View v = new View(this);
        v.setBackgroundColor(Color.parseColor("#2E3342"));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(dp(1), dp(26));
        lp.setMargins(dp(5), 0, dp(5), 0);
        v.setLayoutParams(lp);
        return v;
    }

    private LinearLayout makeRibbonTile(String iconKey, String label, int tintColor, boolean active, Runnable onClick) {
        LinearLayout tile = new LinearLayout(this);
        tile.setOrientation(LinearLayout.VERTICAL);
        tile.setGravity(Gravity.CENTER);
        tile.setMinimumWidth(dp(46));
        tile.setPadding(dp(7), dp(4), dp(7), dp(4));
        LinearLayout.LayoutParams tLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, dp(42));
        tLp.setMargins(dp(1), 0, dp(1), 0);
        tile.setLayoutParams(tLp);

        if (active) {
            GradientDrawable bg = new GradientDrawable();
            bg.setColor(Color.parseColor("#1F2F57"));
            bg.setStroke(dp(1), Color.parseColor("#4B75D6"));
            bg.setCornerRadius(dp(6));
            tile.setBackground(bg);
        }

        ImageView iv = new ImageView(this);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(18), dp(18)));
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, active ? Color.WHITE : tintColor));
        tile.addView(iv);

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(9.5f);
        tv.setTypeface(active ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        tv.setSingleLine(true);
        tv.setMaxLines(1);
        tv.setTextColor(active ? Color.WHITE : Color.parseColor("#C4C9D4"));
        LinearLayout.LayoutParams lLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lLp.topMargin = dp(2);
        tile.addView(tv, lLp);

        tile.setOnClickListener(v -> onClick.run());
        return tile;
    }

    private void rebuildModeRibbon() {
        if (modeRibbonRow == null) return;
        modeRibbonRow.removeAllViews();

        // Cluster 1: Quick Undo / Redo
        modeRibbonRow.addView(makeRibbonTile("undo", "Undo", Color.parseColor("#C8CDD8"), false, () -> dispatchAndNotify("undo")));
        modeRibbonRow.addView(makeRibbonTile("redo", "Redo", Color.parseColor("#C8CDD8"), false, () -> dispatchAndNotify("redo")));
        modeRibbonRow.addView(makeRibbonDivider());

        // Cluster 2: Modeling Modes (color-accented outline icons matching reference bar 3)
        modeRibbonRow.addView(makeRibbonTile("add_cube", "Object", Color.parseColor("#B794F6"), "mode_object".equals(activeMode), () -> switchMode("mode_object")));
        modeRibbonRow.addView(makeRibbonTile("sub_face", "Edit", Color.parseColor("#5EEAD4"), "mode_edit".equals(activeMode), () -> switchMode("mode_edit")));
        modeRibbonRow.addView(makeRibbonTile("mode_sculpt", "Sculpt", Color.parseColor("#FBBF24"), "mode_sculpt".equals(activeMode), () -> switchMode("mode_sculpt")));
        modeRibbonRow.addView(makeRibbonTile("mode_voxel", "Voxel", Color.parseColor("#F472B6"), "mode_voxel".equals(activeMode), () -> switchMode("mode_voxel")));
        modeRibbonRow.addView(makeRibbonDivider());

        // Cluster 3: Coloring, UV & Render Modes
        modeRibbonRow.addView(makeRibbonTile("mode_paint", "Paint", Color.parseColor("#A3E635"), "mode_paint".equals(activeMode), () -> switchMode("mode_paint")));
        modeRibbonRow.addView(makeRibbonTile("mode_uv", "UV", Color.parseColor("#60A5FA"), "mode_uv".equals(activeMode), () -> switchMode("mode_uv")));
        modeRibbonRow.addView(makeRibbonTile("mode_render", "Render", Color.parseColor("#E2E8F0"), "mode_render".equals(activeMode), () -> switchMode("mode_render")));
        modeRibbonRow.addView(makeRibbonDivider());

        // Cluster 4: Rigging & Animation Modes
        modeRibbonRow.addView(makeRibbonTile("mode_rig", "Rig", Color.parseColor("#FB923C"), "mode_rig".equals(activeMode), () -> switchMode("mode_rig")));
        modeRibbonRow.addView(makeRibbonTile("mode_animate", "Animate", Color.parseColor("#FB7185"), "mode_animate".equals(activeMode), () -> switchMode("mode_animate")));
        modeRibbonRow.addView(makeRibbonDivider());

        // Cluster 5: Studio Panels & Toggles (like Explorer / Properties on the right of bar 3)
        modeRibbonRow.addView(makeRibbonTile("wireframe", "Wire", Color.parseColor("#C8CDD8"), wireOverlayOn, () -> {
            wireOverlayOn = !wireOverlayOn;
            glView.toggleWireframe();
            rebuildModeRibbon();
            showStudioToast(wireOverlayOn ? "Wireframe Overlay: ON" : "Wireframe Overlay: OFF");
        }));
        modeRibbonRow.addView(makeRibbonTile("explorer", "Explorer", Color.parseColor("#C8CDD8"), explorerOpen, this::toggleExplorerDrawer));
        modeRibbonRow.addView(makeRibbonTile("timeline", "Timeline", Color.parseColor("#C8CDD8"), timelineOpen, this::toggleTimelinePanel));
    }

    private void dispatchAndNotify(String actionId) {
        String msg = NativeBridge.dispatchAction(actionId);
        glView.reloadMesh();
        rebuildBottomDock();
        refreshSceneUi();
        showStudioToast(msg);
    }

    // ==================== FLOATING BOTTOM DOCK ====================

    private void rebuildBottomDock() {
        bottomDockRow.removeAllViews();
        try {
            String dj = NativeBridge.getDockToolsJson();
            lastDockJson = dj != null ? dj : "";
            JSONArray arr = new JSONArray(lastDockJson);
            for (int i = 0; i < arr.length(); i++) {
                JSONObject o = arr.getJSONObject(i);
                final String id = o.getString("id");
                final String label = o.getString("label");
                final boolean active = o.optBoolean("active", false);
                bottomDockRow.addView(buildDockIconButton(id, label, active, () -> {
                    if (id.startsWith("render_")) {
                        saveExport(id, activeProjectName + "_" + id + ".png");
                    } else if (id.startsWith("export_")) {
                        String ext = id.endsWith("stl") ? ".stl"
                            : (id.endsWith("obj") ? ".obj"
                            : (id.endsWith("fbx") ? ".fbx"
                            : (id.endsWith("usda") ? ".usda" : ".glb")));
                        saveExport(id, activeProjectName + ext);
                    } else if ("paint_color_wheel".equals(id)) {
                        float pr = 0.94f, pg = 0.28f, pb = 0.24f;
                        try {
                            String pc = NativeBridge.execJson("{\"cmd\":\"get_paint_color\"}");
                            JSONObject jo = new JSONObject(pc);
                            JSONArray col = jo.optJSONArray("color");
                            if (col != null && col.length() >= 3) {
                                pr = (float) col.getDouble(0);
                                pg = (float) col.getDouble(1);
                                pb = (float) col.getDouble(2);
                            }
                        } catch (Exception ignored) {}
                        showColorPickerModal("Paint Color", pr, pg, pb, (nr, ng, nb) -> {
                            String cmd = String.format(java.util.Locale.US,
                                "{\"cmd\":\"set_paint_color\",\"color\":[%.4f,%.4f,%.4f]}", nr, ng, nb);
                            NativeBridge.execJson(cmd);
                            String hex = String.format(java.util.Locale.US, "#%02X%02X%02X",
                                Math.round(nr * 255f), Math.round(ng * 255f), Math.round(nb * 255f));
                            showStudioToast("Paint Color " + hex);
                        });
                    } else {
                        dispatchAndNotify(id);
                    }
                }));
            }
        } catch (Exception e) {
            showStudioToast("Dock error: " + e.getMessage());
        }
    }

    private LinearLayout buildDockIconButton(String id, String label, boolean active, Runnable onClick) {
        LinearLayout ll = new LinearLayout(this);
        ll.setOrientation(LinearLayout.VERTICAL);
        ll.setGravity(Gravity.CENTER);
        ll.setMinimumWidth(dp(52));
        ll.setPadding(dp(10), dp(5), dp(10), dp(5));
        boolean isDanger = "delete_obj".equals(id) || "delete_face".equals(id);
        boolean isConfirm = "knife_confirm".equals(id);
        int fgColor = isConfirm ? Color.WHITE
            : (active ? cPillActiveFg()
            : (isDanger ? Color.parseColor("#E07878") : Color.parseColor("#D4D8E0")));
        if (active || isConfirm) {
            GradientDrawable pill = new GradientDrawable();
            pill.setColor(isConfirm ? Color.parseColor("#1EA86B") : cPillActiveBg());
            pill.setCornerRadius(dp(12));
            ll.setBackground(pill);
        }
        ImageView iv = new ImageView(this);
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(19), dp(19)));
        iv.setImageDrawable(new OutlineIconDrawable(this, id, fgColor));
        ll.addView(iv);

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(9.5f);
        tv.setTypeface(active ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        tv.setSingleLine(true);
        tv.setMaxLines(1);
        tv.setEllipsize(null);
        tv.setGravity(Gravity.CENTER);
        tv.setTextColor(fgColor);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tlp.topMargin = dp(2);
        ll.addView(tv, tlp);

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(2);
        lp.rightMargin = dp(2);
        ll.setLayoutParams(lp);
        ll.setOnClickListener(v -> onClick.run());
        return ll;
    }

    private ImageView makeTopIconBtn(String key, boolean active, Runnable onClick) {
        ImageView iv = new ImageView(this);
        int pad = dp(8);
        iv.setPadding(pad, pad, pad, pad);
        iv.setImageDrawable(new OutlineIconDrawable(this, key, active));
        iv.setLayoutParams(new LinearLayout.LayoutParams(dp(34), dp(34)));
        iv.setOnClickListener(v -> onClick.run());
        return iv;
    }

    private View makeSidebarGhostBtn(String text, Runnable onClick) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(12.5f);
        tv.setGravity(Gravity.CENTER);
        tv.setTextColor(Color.parseColor("#D0D0D0"));
        tv.setPadding(dp(10), dp(9), dp(10), dp(9));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#1B1B1B"));
        bg.setCornerRadius(dp(10));
        bg.setStroke(dp(1), Color.parseColor("#383838"));
        tv.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(8);
        tv.setLayoutParams(lp);
        tv.setOnClickListener(v -> onClick.run());
        return tv;
    }

    private LinearLayout makeTopIconTab(String iconKey, String label, View.OnClickListener listener,
                                        ViewRef<ImageView> iconOut, ViewRef<TextView> labelOut) {
        LinearLayout tab = new LinearLayout(this);
        tab.setOrientation(LinearLayout.HORIZONTAL);
        tab.setGravity(Gravity.CENTER_VERTICAL);
        tab.setPadding(dp(9), dp(7), dp(10), dp(7));

        ImageView iv = new ImageView(this);
        iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, true));
        tab.addView(iv, new LinearLayout.LayoutParams(dp(14), dp(14)));

        TextView tv = new TextView(this);
        tv.setText(" " + label);
        tv.setTextSize(11f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.WHITE);
        tv.setSingleLine(true);
        tab.addView(tv);

        if (iconOut != null) iconOut.set(iv);
        if (labelOut != null) labelOut.set(tv);
        tab.setOnClickListener(listener);
        return tab;
    }

    private void setTopTabHighlight(ImageView iv, TextView tv, String iconKey, boolean active) {
        int col = active ? cAccent() : Color.WHITE;
        if (iv != null) iv.setImageDrawable(new OutlineIconDrawable(this, iconKey, col));
        if (tv != null) tv.setTextColor(col);
        rebuildModeRibbon();
    }

    private TextView makeTopMenuTab(String text, View.OnClickListener listener) {
        TextView tv = new TextView(this);
        tv.setText(text);
        tv.setTextSize(12.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.WHITE);
        tv.setGravity(Gravity.CENTER);
        tv.setSingleLine(true);
        tv.setPadding(dp(11), dp(8), dp(11), dp(8));
        tv.setOnClickListener(listener);
        return tv;
    }

    private View makeVerticalDivider() {
        View v = new View(this);
        v.setBackground(new GradientDrawable(
            GradientDrawable.Orientation.TOP_BOTTOM,
            new int[]{Color.TRANSPARENT, Color.parseColor("#9A9A9A"), Color.TRANSPARENT}
        ));
        v.setLayoutParams(new LinearLayout.LayoutParams(dp(1), dp(22)));
        return v;
    }

    private View makeSpacer(int w) {
        View v = new View(this);
        v.setLayoutParams(new LinearLayout.LayoutParams(w, dp(1)));
        return v;
    }

    // ==================== PROJECT STORAGE & IO ====================

    private void saveCurrentProjectSilently() {
        if (!autoSaveProjects || !hasActiveSession) return;
        NativeBridge.dispatchAction("save_project");
        byte[] data = NativeBridge.getLastExportBytes();
        if (data != null && data.length > 0) {
            try (FileOutputStream fos = new FileOutputStream(new File(getProjectsDir(), activeProjectName + ".fmproj"))) {
                fos.write(data);
            } catch (Exception ignored) {}
        }
    }

    private File[] getProjectFiles() {
        File[] files = getProjectsDir().listFiles();
        if (files == null) return new File[0];
        Arrays.sort(files, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
        return files;
    }

    private View buildLauncherProjectCard(final File f, final boolean isSelected, final SimpleDateFormat sdf) {
        final String fn = f.getName();
        final boolean isDir = f.isDirectory();

        FrameLayout outer = new FrameLayout(this);
        GradientDrawable cardBg = new GradientDrawable();
        cardBg.setColor(Color.parseColor(isSelected ? "#17171B" : "#121215"));
        cardBg.setCornerRadius(dp(16));
        cardBg.setStroke(isSelected ? dp(2) : dp(1), Color.parseColor(isSelected ? "#F4F4F6" : "#24242A"));
        outer.setBackground(cardBg);
        outer.setClipToOutline(true);

        if (isSelected) {
            View accentBar = new View(this);
            GradientDrawable ab = new GradientDrawable();
            ab.setColor(Color.parseColor("#F4F4F6"));
            ab.setCornerRadii(new float[]{ dp(14), dp(14), 0, 0, 0, 0, dp(14), dp(14) });
            accentBar.setBackground(ab);
            outer.addView(accentBar, new FrameLayout.LayoutParams(dp(5), ViewGroup.LayoutParams.MATCH_PARENT, Gravity.START));
        }

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(isSelected ? 16 : 14), dp(13), dp(14), dp(13));

        FrameLayout iconBox = new FrameLayout(this);
        GradientDrawable ibBg = new GradientDrawable();
        ibBg.setColor(Color.parseColor("#1B1B20"));
        ibBg.setCornerRadius(dp(11));
        ibBg.setStroke(dp(1), Color.parseColor("#2D2D34"));
        iconBox.setBackground(ibBg);
        iconBox.addView(
            makeLauncherVectorIcon(isDir ? "folder" : "cube", Color.parseColor("#F0F0F4"), 21),
            new FrameLayout.LayoutParams(dp(21), dp(21), Gravity.CENTER));
        row.addView(iconBox, new LinearLayout.LayoutParams(dp(44), dp(44)));

        LinearLayout textCol = new LinearLayout(this);
        textCol.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        tlp.leftMargin = dp(14);

        TextView tName = new TextView(this);
        tName.setText(fn);
        tName.setTextSize(15f);
        tName.setTypeface(Typeface.DEFAULT_BOLD);
        tName.setTextColor(Color.parseColor("#F5F5F8"));
        tName.setSingleLine(true);
        tName.setEllipsize(android.text.TextUtils.TruncateAt.END);
        textCol.addView(tName);

        LinearLayout metaRow = new LinearLayout(this);
        metaRow.setOrientation(LinearLayout.HORIZONTAL);
        metaRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams mrLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        mrLp.topMargin = dp(4);

        long kb = Math.max(1, f.length() / 1024);
        metaRow.addView(makeLauncherVectorIcon("db", Color.parseColor("#868690"), 12));

        TextView tSize = new TextView(this);
        tSize.setText(" " + kb + " KB  •  ");
        tSize.setTextSize(11.5f);
        tSize.setTextColor(Color.parseColor("#868690"));
        metaRow.addView(tSize);

        metaRow.addView(makeLauncherVectorIcon("cal", Color.parseColor("#868690"), 12));

        TextView tDate = new TextView(this);
        tDate.setText(" " + sdf.format(new Date(f.lastModified())));
        tDate.setTextSize(11.5f);
        tDate.setTextColor(Color.parseColor("#868690"));
        metaRow.addView(tDate);

        textCol.addView(metaRow, mrLp);
        row.addView(textCol, tlp);

        FrameLayout dotsBtn = new FrameLayout(this);
        dotsBtn.addView(makeLauncherVectorIcon("dots", Color.parseColor("#9A9AA4"), 16),
            new FrameLayout.LayoutParams(dp(16), dp(16), Gravity.CENTER));
        dotsBtn.setOnClickListener(v -> {
            selectedProjectFile = fn;
            refreshProjectList();
            showCustomMenu(v, fn, new MenuEntry[]{
                new MenuEntry("open", isDir ? "Open Assets" : "Open Project", "", () -> {
                    if (isDir) { showEditor(); showAssetManagerModal(0); }
                    else if (isSupported3DModel(fn)) loadModelFromFile(f);
                    else showStudioToast("File: " + fn);
                }),
                new MenuEntry("delete", "Delete", "", () -> {
                    showCustomConfirmModal("Delete File", "Remove " + fn + " from projects?", "Delete", () -> {
                        f.delete();
                        if (fn.equals(selectedProjectFile)) selectedProjectFile = "";
                        refreshProjectList();
                    });
                })
            });
        });
        row.addView(dotsBtn, new LinearLayout.LayoutParams(dp(34), dp(36)));

        row.addView(makeLauncherVectorIcon("chevron", Color.parseColor("#8A8A94"), 15));

        outer.addView(row, new FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        outer.setOnClickListener(v -> {
            selectedProjectFile = fn;
            if (isDir) {
                showEditor();
                showAssetManagerModal(0);
            } else if (isSupported3DModel(fn)) {
                loadModelFromFile(f);
            } else {
                refreshProjectList();
                showStudioToast("Selected: " + fn);
            }
        });
        outer.setOnLongClickListener(v -> {
            showCustomConfirmModal("Delete File", "Remove " + fn + " from projects?", "Delete", () -> {
                f.delete();
                if (fn.equals(selectedProjectFile)) selectedProjectFile = "";
                refreshProjectList();
            });
            return true;
        });
        return outer;
    }

    private void refreshProjectList() {
        projectGridContainer.removeAllViews();
        File[] allFiles = getProjectFiles();
        java.util.List<File> filtered = new java.util.ArrayList<>();
        for (File f : allFiles) {
            if (projectSearchQuery.isEmpty() || f.getName().toLowerCase(Locale.US).contains(projectSearchQuery)) {
                filtered.add(f);
            }
        }
        if (projectsCountLabel != null) {
            projectsCountLabel.setText("(" + filtered.size() + ")");
        }

        if (filtered.isEmpty()) {
            TextView empty = new TextView(this);
            empty.setText(allFiles.length == 0
                ? "Tap  + New Project  to start with a Default Cube."
                : "No projects matching '" + projectSearchQuery + "'");
            empty.setTextSize(14f);
            empty.setTextColor(Color.parseColor("#70707A"));
            empty.setPadding(dp(4), dp(28), dp(4), dp(28));
            projectGridContainer.addView(empty);
            return;
        }

        if (selectedProjectFile.isEmpty()) {
            selectedProjectFile = filtered.get(0).getName();
        }
        SimpleDateFormat sdf = new SimpleDateFormat("MMM dd, HH:mm", Locale.US);

        if (!projectGridMode) {
            for (final File f : filtered) {
                boolean isSel = f.getName().equals(selectedProjectFile);
                View card = buildLauncherProjectCard(f, isSel, sdf);
                LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                clp.bottomMargin = dp(11);
                projectGridContainer.addView(card, clp);
            }
        } else {
            for (int i = 0; i < filtered.size(); i += 2) {
                LinearLayout pair = new LinearLayout(this);
                pair.setOrientation(LinearLayout.HORIZONTAL);
                LinearLayout.LayoutParams plp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                plp.bottomMargin = dp(11);

                File f1 = filtered.get(i);
                View c1 = buildLauncherProjectCard(f1, f1.getName().equals(selectedProjectFile), sdf);
                LinearLayout.LayoutParams lp1 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                lp1.rightMargin = dp(6);
                pair.addView(c1, lp1);

                if (i + 1 < filtered.size()) {
                    File f2 = filtered.get(i + 1);
                    View c2 = buildLauncherProjectCard(f2, f2.getName().equals(selectedProjectFile), sdf);
                    LinearLayout.LayoutParams lp2 = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                    lp2.leftMargin = dp(6);
                    pair.addView(c2, lp2);
                } else {
                    pair.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1f));
                }
                projectGridContainer.addView(pair, plp);
            }
        }
    }

    private void showMainMenu() {
        dismissPopovers();
        dismissModal();
        resumeBtn.setVisibility(hasActiveSession ? View.VISIBLE : View.GONE);
        refreshProjectList();
        editorChrome.setVisibility(View.GONE);
        mainMenuOverlay.setVisibility(View.VISIBLE);
    }

    private void showEditor() {
        mainMenuOverlay.setVisibility(View.GONE);
        editorChrome.setVisibility(View.VISIBLE);
        refreshSceneUi();
    }

    private void saveExport(String actionId, String filename) {
        String msg = NativeBridge.dispatchAction(actionId);
        try {
            byte[] bytes = NativeBridge.getLastExportBytes();
            File out = new File(getProjectsDir(), filename);
            try (FileOutputStream fos = new FileOutputStream(out)) { fos.write(bytes); }
            showStudioToast(msg + " -> " + out.getName());
        } catch (Exception e) {
            showStudioToast("Save failed: " + e.getMessage());
        }
    }

    private File getProjectsDir() {
        File dir = getExternalFilesDir("ForgeMesh");
        if (dir == null) dir = new File(getFilesDir(), "ForgeMesh");
        if (!dir.exists()) dir.mkdirs();
        return dir;
    }

    private static boolean isSupported3DModel(String filename) {
        if (filename == null) return false;
        String lower = filename.toLowerCase(Locale.US);
        return lower.endsWith(".fmproj") || lower.endsWith(".obj") || lower.endsWith(".glb") || lower.endsWith(".gltf")
            || lower.endsWith(".fbx") || lower.endsWith(".stl") || lower.endsWith(".ply")
            || lower.endsWith(".dae") || lower.endsWith(".off") || lower.endsWith(".usda")
            || lower.endsWith(".usd");
    }

    private String getDisplayNameFromUri(Uri uri) {
        if (uri == null) return "model.obj";
        try (Cursor cursor = getContentResolver().query(uri, null, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (idx >= 0) {
                    String name = cursor.getString(idx);
                    if (name != null && !name.trim().isEmpty()) return name.trim();
                }
            }
        } catch (Exception ignored) {}
        String path = uri.getLastPathSegment();
        if (path != null && !path.isEmpty()) {
            int slash = path.lastIndexOf('/');
            return slash >= 0 ? path.substring(slash + 1) : path;
        }
        return "model.obj";
    }

    private void launchModelPicker() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        startActivityForResult(intent, REQ_OPEN_OBJ);
    }

    private void loadModelFromFile(File f) {
        try (FileInputStream fis = new FileInputStream(f)) {
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            int n;
            while ((n = fis.read(buf)) > 0) bos.write(buf, 0, n);
            String fn = f.getName();
            boolean isProj = fn.toLowerCase(Locale.US).endsWith(".fmproj");
            if (!isProj) {
                NativeBridge.dispatchAction("new_default_cube");
                NativeBridge.dispatchAction("delete_obj");
            }
            String msg = NativeBridge.importModel(fn, bos.toByteArray(), !isProj && autoFitImports);
            int dot = fn.lastIndexOf('.');
            activeProjectName = dot > 0 ? fn.substring(0, dot) : fn;
            hasActiveSession = true;
            glView.reloadMesh();
            refreshSceneUi();
            showEditor();
            showStudioToast(msg);
        } catch (Exception e) {
            showStudioToast("Import failed: " + e.getMessage());
        }
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req == REQ_OPEN_OBJ && res == RESULT_OK && data != null && data.getData() != null) {
            Uri uri = data.getData();
            String displayName = getDisplayNameFromUri(uri);
            try (InputStream is = getContentResolver().openInputStream(uri)) {
                if (is != null) {
                    ByteArrayOutputStream bos = new ByteArrayOutputStream();
                    byte[] buf = new byte[16384];
                    int n;
                    while ((n = is.read(buf)) > 0) bos.write(buf, 0, n);
                    byte[] modelBytes = bos.toByteArray();
                    if (!displayName.toLowerCase(Locale.US).endsWith(".fmproj")) {
                        cacheAssetBytes("models", displayName, modelBytes);
                    }
                    String msg = NativeBridge.importModel(displayName, modelBytes, autoFitImports);
                    int dot = displayName.lastIndexOf('.');
                    if (dot > 0) activeProjectName = displayName.substring(0, dot);
                    hasActiveSession = true;
                    glView.reloadMesh();
                    refreshSceneUi();
                    showEditor();
                    showStudioToast(msg);
                }
            } catch (Exception e) {
                showStudioToast("Import failed: " + e.getMessage());
            }
        } else if (req == REQ_OPEN_TEX && res == RESULT_OK && data != null && data.getData() != null) {
            applyTextureFromUri(data.getData(), pendingTexObjId);
        } else if (req == REQ_ASSET_MODEL && res == RESULT_OK && data != null && data.getData() != null) {
            importAssetModelFromUri(data.getData());
        } else if (req == REQ_ASSET_TEX && res == RESULT_OK && data != null && data.getData() != null) {
            importAssetTextureFromUri(data.getData());
        } else if (req == REQ_VFX_TEX && res == RESULT_OK && data != null && data.getData() != null) {
            applyVfxTextureFromUri(data.getData(), false);
        } else if (req == REQ_VFX_FLIPBOOK && res == RESULT_OK && data != null && data.getData() != null) {
            applyVfxTextureFromUri(data.getData(), true);
        }
    }

    private void launchTexturePicker(long objId) {
        pendingTexObjId = objId;
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("image/*");
        startActivityForResult(intent, REQ_OPEN_TEX);
    }

    private void applyTextureFromUri(Uri uri, long objId) {
        try (InputStream is = getContentResolver().openInputStream(uri)) {
            if (is == null) { showStudioToast("Cannot open image"); return; }
            Bitmap bmp = BitmapFactory.decodeStream(is);
            if (bmp == null) { showStudioToast("Unsupported image format"); return; }
            int maxDim = 256;
            int w = bmp.getWidth();
            int h = bmp.getHeight();
            if (w > maxDim || h > maxDim) {
                float scale = Math.min((float) maxDim / w, (float) maxDim / h);
                int nw = Math.max(1, Math.round(w * scale));
                int nh = Math.max(1, Math.round(h * scale));
                Bitmap scaled = Bitmap.createScaledBitmap(bmp, nw, nh, true);
                if (scaled != bmp) bmp.recycle();
                bmp = scaled;
                w = nw;
                h = nh;
            }
            String texName = sanitizeAssetFilename(getDisplayNameFromUri(uri), "texture.png");
            if (!texName.toLowerCase(Locale.US).endsWith(".png")) {
                int d = texName.lastIndexOf('.');
                texName = (d > 0 ? texName.substring(0, d) : texName) + ".png";
            }
            saveBitmapToAssetTextures(bmp, texName);
            applyTextureBitmapToObject(bmp, objId, texName);
            bmp.recycle();
        } catch (Exception e) {
            showStudioToast("Texture failed: " + e.getMessage());
        }
    }

    private void execJsonAndRefresh(String json) {
        NativeBridge.execJson(json);
        glView.reloadMesh();
        refreshSceneUi();
    }

    private interface ColorPickCallback {
        void onPick(float r, float g, float b);
    }

    private interface WheelChangeListener {
        void onWheelChanged(float hueDeg, float sat);
    }

    private final class ColorWheelView extends View {
        private final Paint huePaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint satPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint valDimPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint borderPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint thumbFill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint thumbWhite = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint thumbDark = new Paint(Paint.ANTI_ALIAS_FLAG);
        private float hueDeg = 0f;
        private float sat = 0f;
        private float val = 1f;
        private float cx, cy, radius;
        private WheelChangeListener listener;

        ColorWheelView(android.content.Context ctx) {
            super(ctx);
            borderPaint.setStyle(Paint.Style.STROKE);
            borderPaint.setStrokeWidth(dp(2));
            borderPaint.setColor(Color.parseColor("#555555"));
            thumbFill.setStyle(Paint.Style.FILL);
            thumbWhite.setStyle(Paint.Style.STROKE);
            thumbWhite.setStrokeWidth(dp(2));
            thumbWhite.setColor(Color.WHITE);
            thumbDark.setStyle(Paint.Style.STROKE);
            thumbDark.setStrokeWidth(dp(4));
            thumbDark.setColor(Color.argb(200, 0, 0, 0));
            valDimPaint.setStyle(Paint.Style.FILL);
        }

        void setListener(WheelChangeListener l) { this.listener = l; }

        void setHsv(float h, float sVal, float vVal) {
            this.hueDeg = ((h % 360f) + 360f) % 360f;
            this.sat = Math.max(0f, Math.min(1f, sVal));
            this.val = Math.max(0f, Math.min(1f, vVal));
            invalidate();
        }

        @Override
        protected void onSizeChanged(int w, int h, int oldw, int oldh) {
            super.onSizeChanged(w, h, oldw, oldh);
            cx = w * 0.5f;
            cy = h * 0.5f;
            radius = Math.max(dp(20), Math.min(w, h) * 0.5f - dp(10));
            int[] wheelColors = new int[]{
                0xFFFF0000, 0xFFFFFF00, 0xFF00FF00, 0xFF00FFFF,
                0xFF0000FF, 0xFFFF00FF, 0xFFFF0000
            };
            huePaint.setShader(new SweepGradient(cx, cy, wheelColors, null));
            satPaint.setShader(new RadialGradient(
                cx, cy, radius, 0xFFFFFFFF, 0x00FFFFFF, Shader.TileMode.CLAMP));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            if (radius <= 0f) return;
            canvas.drawCircle(cx, cy, radius, huePaint);
            canvas.drawCircle(cx, cy, radius, satPaint);
            int dimAlpha = Math.max(0, Math.min(220, Math.round((1f - val) * 210f)));
            if (dimAlpha > 0) {
                valDimPaint.setColor(Color.argb(dimAlpha, 0, 0, 0));
                canvas.drawCircle(cx, cy, radius, valDimPaint);
            }
            canvas.drawCircle(cx, cy, radius, borderPaint);

            double rad = Math.toRadians(hueDeg);
            float tx = cx + (float) Math.cos(rad) * (sat * radius);
            float ty = cy + (float) Math.sin(rad) * (sat * radius);
            float thumbR = dp(10);
            thumbFill.setColor(Color.HSVToColor(new float[]{hueDeg, sat, val}));
            canvas.drawCircle(tx, ty, thumbR, thumbFill);
            canvas.drawCircle(tx, ty, thumbR, thumbDark);
            canvas.drawCircle(tx, ty, thumbR, thumbWhite);
        }

        @Override
        public boolean onTouchEvent(MotionEvent event) {
            int act = event.getActionMasked();
            if (act == MotionEvent.ACTION_DOWN || act == MotionEvent.ACTION_MOVE) {
                if (getParent() != null) getParent().requestDisallowInterceptTouchEvent(true);
                float dx = event.getX() - cx;
                float dy = event.getY() - cy;
                float dist = (float) Math.hypot(dx, dy);
                float newSat = Math.max(0f, Math.min(1f, dist / Math.max(1f, radius)));
                float deg = (float) Math.toDegrees(Math.atan2(dy, dx));
                if (deg < 0f) deg += 360f;
                this.hueDeg = deg;
                this.sat = newSat;
                invalidate();
                if (listener != null) listener.onWheelChanged(hueDeg, sat);
                return true;
            }
            return super.onTouchEvent(event);
        }
    }

    private void showColorPickerModal(String title, float initR, float initG, float initB, ColorPickCallback cb) {
        dismissPopovers();
        dismissModal();

        final float[] hsv = new float[3];
        Color.RGBToHSV(
            Math.max(0, Math.min(255, Math.round(initR * 255f))),
            Math.max(0, Math.min(255, Math.round(initG * 255f))),
            Math.max(0, Math.min(255, Math.round(initB * 255f))),
            hsv
        );
        final int[] rgb = new int[]{
            Math.max(0, Math.min(255, Math.round(initR * 255f))),
            Math.max(0, Math.min(255, Math.round(initG * 255f))),
            Math.max(0, Math.min(255, Math.round(initB * 255f)))
        };
        final boolean[] syncing = new boolean[]{false};

        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(16), dp(14), dp(16), dp(14));
        GradientDrawable cBg = new GradientDrawable();
        cBg.setColor(Color.parseColor("#181818"));
        cBg.setCornerRadius(dp(16));
        cBg.setStroke(dp(1), Color.parseColor("#3C3C3C"));
        card.setBackground(cBg);
        card.setClickable(true);

        // Header row with title + live color swatch preview
        LinearLayout topRow = new LinearLayout(this);
        topRow.setOrientation(LinearLayout.HORIZONTAL);
        topRow.setGravity(Gravity.CENTER_VERTICAL);
        TextView tTitle = new TextView(this);
        tTitle.setText(title);
        tTitle.setTextSize(15f);
        tTitle.setTypeface(Typeface.DEFAULT_BOLD);
        tTitle.setTextColor(Color.WHITE);
        topRow.addView(tTitle, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        final View preview = new View(this);
        final GradientDrawable prevBg = new GradientDrawable();
        prevBg.setCornerRadius(dp(8));
        prevBg.setStroke(dp(1), Color.parseColor("#777777"));
        prevBg.setColor(Color.rgb(rgb[0], rgb[1], rgb[2]));
        preview.setBackground(prevBg);
        topRow.addView(preview, new LinearLayout.LayoutParams(dp(58), dp(26)));
        card.addView(topRow);

        ScrollView scroll = new ScrollView(this);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setGravity(Gravity.CENTER_HORIZONTAL);
        body.setPadding(0, dp(8), 0, dp(4));

        // Interactive Circle Color Wheel (Hue + Saturation)
        final ColorWheelView wheel = new ColorWheelView(this);
        wheel.setHsv(hsv[0], hsv[1], hsv[2]);
        LinearLayout.LayoutParams wLp = new LinearLayout.LayoutParams(dp(190), dp(190));
        wLp.bottomMargin = dp(8);
        body.addView(wheel, wLp);

        // Hex input row
        LinearLayout hexRow = new LinearLayout(this);
        hexRow.setOrientation(LinearLayout.HORIZONTAL);
        hexRow.setGravity(Gravity.CENTER_VERTICAL);
        final EditText hexInput = new EditText(this);
        hexInput.setText(String.format(Locale.US, "#%02X%02X%02X", rgb[0], rgb[1], rgb[2]));
        hexInput.setTextColor(Color.WHITE);
        hexInput.setTextSize(12.5f);
        hexInput.setSingleLine(true);
        hexInput.setPadding(dp(10), dp(6), dp(10), dp(6));
        GradientDrawable hBg = new GradientDrawable();
        hBg.setColor(Color.parseColor("#242424"));
        hBg.setCornerRadius(dp(8));
        hBg.setStroke(dp(1), Color.parseColor("#444444"));
        hexInput.setBackground(hBg);
        hexRow.addView(hexInput, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        hexRow.addView(makeSpacer(dp(6)));

        final SeekBar[] bars = new SeekBar[4]; // 0=Brightness(V), 1=R, 2=G, 3=B
        final TextView[] vals = new TextView[4];
        final Runnable refreshAll = () -> {
            int colInt = Color.rgb(rgb[0], rgb[1], rgb[2]);
            prevBg.setColor(colInt);
            wheel.setHsv(hsv[0], hsv[1], hsv[2]);
            if (!syncing[0]) {
                hexInput.setText(String.format(Locale.US, "#%02X%02X%02X", rgb[0], rgb[1], rgb[2]));
            }
            vals[0].setText(String.valueOf(Math.round(hsv[2] * 100f)) + "%");
            vals[1].setText(String.valueOf(rgb[0]));
            vals[2].setText(String.valueOf(rgb[1]));
            vals[3].setText(String.valueOf(rgb[2]));
        };

        hexRow.addView(makeMiniChip("Apply Hex", v -> {
            try {
                String txt = hexInput.getText().toString().trim();
                if (!txt.startsWith("#")) txt = "#" + txt;
                int parsed = Color.parseColor(txt);
                syncing[0] = true;
                rgb[0] = Color.red(parsed);
                rgb[1] = Color.green(parsed);
                rgb[2] = Color.blue(parsed);
                Color.RGBToHSV(rgb[0], rgb[1], rgb[2], hsv);
                bars[0].setProgress(Math.round(hsv[2] * 100f));
                bars[1].setProgress(rgb[0]);
                bars[2].setProgress(rgb[1]);
                bars[3].setProgress(rgb[2]);
                syncing[0] = false;
                refreshAll.run();
            } catch (Exception ignored) {
                showStudioToast("Invalid hex (use #RRGGBB)");
            }
        }));
        LinearLayout.LayoutParams hrLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        hrLp.bottomMargin = dp(6);
        body.addView(hexRow, hrLp);

        String[] labels = {"Val", "R", "G", "B"};
        int[] maxes = {100, 255, 255, 255};
        int[] inits = {Math.round(hsv[2] * 100f), rgb[0], rgb[1], rgb[2]};

        for (int i = 0; i < 4; i++) {
            final int idx = i;
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(0, dp(2), 0, dp(2));

            TextView lbl = new TextView(this);
            lbl.setText(labels[i]);
            lbl.setTextSize(11f);
            lbl.setTextColor(Color.parseColor("#B0B0B0"));
            row.addView(lbl, new LinearLayout.LayoutParams(dp(26), ViewGroup.LayoutParams.WRAP_CONTENT));

            SeekBar sb = new SeekBar(this);
            sb.setMax(maxes[i]);
            sb.setProgress(inits[i]);
            bars[i] = sb;
            row.addView(sb, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

            TextView vt = new TextView(this);
            vt.setTextSize(10.5f);
            vt.setTextColor(Color.WHITE);
            vt.setGravity(Gravity.END);
            vals[i] = vt;
            row.addView(vt, new LinearLayout.LayoutParams(dp(36), ViewGroup.LayoutParams.WRAP_CONTENT));
            body.addView(row, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

            sb.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
                @Override public void onProgressChanged(SeekBar seekBar, int progress, boolean fromUser) {
                    if (!fromUser || syncing[0]) return;
                    syncing[0] = true;
                    if (idx == 0) {
                        hsv[2] = bars[0].getProgress() / 100f;
                        int c = Color.HSVToColor(hsv);
                        rgb[0] = Color.red(c);
                        rgb[1] = Color.green(c);
                        rgb[2] = Color.blue(c);
                        bars[1].setProgress(rgb[0]);
                        bars[2].setProgress(rgb[1]);
                        bars[3].setProgress(rgb[2]);
                    } else {
                        rgb[0] = bars[1].getProgress();
                        rgb[1] = bars[2].getProgress();
                        rgb[2] = bars[3].getProgress();
                        Color.RGBToHSV(rgb[0], rgb[1], rgb[2], hsv);
                        bars[0].setProgress(Math.round(hsv[2] * 100f));
                    }
                    syncing[0] = false;
                    refreshAll.run();
                }
                @Override public void onStartTrackingTouch(SeekBar seekBar) {}
                @Override public void onStopTrackingTouch(SeekBar seekBar) {}
            });
        }

        wheel.setListener((newH, newS) -> {
            syncing[0] = true;
            hsv[0] = newH;
            hsv[1] = newS;
            if (hsv[2] < 0.05f) {
                hsv[2] = 0.85f;
                bars[0].setProgress(85);
            }
            int c = Color.HSVToColor(hsv);
            rgb[0] = Color.red(c);
            rgb[1] = Color.green(c);
            rgb[2] = Color.blue(c);
            bars[1].setProgress(rgb[0]);
            bars[2].setProgress(rgb[1]);
            bars[3].setProgress(rgb[2]);
            syncing[0] = false;
            refreshAll.run();
        });
        refreshAll.run();

        scroll.addView(body);
        LinearLayout.LayoutParams sLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f);
        card.addView(scroll, sLp);

        LinearLayout btnRow = new LinearLayout(this);
        btnRow.setOrientation(LinearLayout.HORIZONTAL);
        btnRow.setGravity(Gravity.END);
        btnRow.setPadding(0, dp(8), 0, 0);
        btnRow.addView(makeMiniChip("Cancel", v -> dismissModal()));
        btnRow.addView(makeSpacer(dp(8)));
        TextView okBtn = makeMiniChip("Apply Color", v -> {
            dismissModal();
            cb.onPick(rgb[0] / 255f, rgb[1] / 255f, rgb[2] / 255f);
        });
        okBtn.setTextColor(Color.BLACK);
        GradientDrawable okBg = new GradientDrawable();
        okBg.setColor(Color.WHITE);
        okBg.setCornerRadius(dp(8));
        okBtn.setBackground(okBg);
        btnRow.addView(okBtn);
        card.addView(btnRow);

        int maxH = Math.min(dp(460), Math.round(getResources().getDisplayMetrics().heightPixels * 0.88f));
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(dp(340), maxH, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
    }

    // ==================== MONOCHROME STUDIO SETTINGS MODAL ====================

    private void saveStudioPrefs() {
        getSharedPreferences("forgemesh_prefs", MODE_PRIVATE).edit()
            .putBoolean("material_you_enabled", materialYouEnabled)
            .putBoolean("show_stats_hud", showStatsHud)
            .putBoolean("auto_fit_imports", autoFitImports)
            .putBoolean("auto_save_projects", autoSaveProjects)
            .putFloat("orbit_sensitivity", orbitSensitivity)
            .putBoolean("invert_orbit_y", invertOrbitY)
            .putInt("default_shading_idx", defaultShadingIdx)
            .putBoolean("mcp_remote_enabled", mcpRemoteEnabled)
            .putBoolean("mcp_local_enabled", mcpLocalEnabled)
            .putBoolean("mcp_live_watch", mcpLiveWatch)
            .putInt("mcp_live_step_ms", mcpLiveStepMs)
            .putString("mcp_worker_url", mcpWorkerUrl)
            .putString("mcp_token", mcpToken)
            .apply();
    }

    private LinearLayout makeSettingsRow(String label, String sublabel) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(6), 0, dp(6));

        LinearLayout textCol = new LinearLayout(this);
        textCol.setOrientation(LinearLayout.VERTICAL);
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(12.5f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(Color.parseColor("#ECECEC"));
        textCol.addView(tv);
        if (sublabel != null && !sublabel.isEmpty()) {
            TextView sub = new TextView(this);
            sub.setText(sublabel);
            sub.setTextSize(10f);
            sub.setTypeface(Typeface.MONOSPACE);
            sub.setTextColor(Color.parseColor("#8E8E8E"));
            textCol.addView(sub);
        }
        row.addView(textCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        return row;
    }

    private View makeSettingsDivider() {
        View div = new View(this);
        div.setBackgroundColor(Color.parseColor("#353535"));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1));
        lp.topMargin = dp(6);
        lp.bottomMargin = dp(4);
        div.setLayoutParams(lp);
        return div;
    }

    private void showSettingsModal() {
        dismissPopovers();
        dismissModal();

        LinearLayout card = makeModalCard("Settings");

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(0, dp(4), 0, dp(8));

        // --- APPEARANCE ---
        body.addView(makePanelSectionLabel("APPEARANCE"));

        LinearLayout themeRow = makeSettingsRow("Theme Style", materialYouEnabled ? "Material You tint" : "Monochrome studio");
        LinearLayout themeChips = new LinearLayout(this);
        themeChips.setOrientation(LinearLayout.HORIZONTAL);
        themeChips.addView(makeStudioToggleChip("Mono", !materialYouEnabled, v -> {
            materialYouEnabled = false;
            saveStudioPrefs();
            applyThemeLive();
            showSettingsModal();
        }));
        TextView myChip = makeStudioToggleChip("MatYou", materialYouEnabled, v -> {
            materialYouEnabled = true;
            saveStudioPrefs();
            applyThemeLive();
            showSettingsModal();
        });
        LinearLayout.LayoutParams myLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        myLp.leftMargin = dp(4);
        themeChips.addView(myChip, myLp);
        themeRow.addView(themeChips);
        body.addView(themeRow);

        LinearLayout hudRow = makeSettingsRow("Viewport Stats HUD", "Tris / Verts / GPU badge");
        hudRow.addView(makeStudioToggleChip(showStatsHud ? "ON" : "OFF", showStatsHud, v -> {
            showStatsHud = !showStatsHud;
            if (statsBadge != null) statsBadge.setVisibility(showStatsHud ? View.VISIBLE : View.GONE);
            saveStudioPrefs();
            showSettingsModal();
        }));
        body.addView(hudRow);

        LinearLayout gridRow = makeSettingsRow("Floor Grid", "Toggle studio ground grid");
        gridRow.addView(makeStudioToggleChip("Toggle", false, v -> {
            dispatchAndNotify("render_grid_toggle");
        }));
        body.addView(gridRow);

        body.addView(makeSettingsDivider());

        // --- VIEWPORT & CAMERA ---
        body.addView(makePanelSectionLabel("VIEWPORT & CAMERA"));

        LinearLayout sensRow = makeSettingsRow("Orbit Speed", String.format(Locale.US, "%.1fx sensitivity", orbitSensitivity));
        LinearLayout sensCtrls = new LinearLayout(this);
        sensCtrls.setOrientation(LinearLayout.HORIZONTAL);
        sensCtrls.setGravity(Gravity.CENTER_VERTICAL);
        sensCtrls.addView(makeWinIconCtrl("minus", v -> {
            orbitSensitivity = Math.max(0.4f, Math.round((orbitSensitivity - 0.2f) * 10f) / 10f);
            if (glView != null) glView.setOrbitSensitivity(orbitSensitivity);
            saveStudioPrefs();
            showSettingsModal();
        }));
        TextView sensVal = new TextView(this);
        sensVal.setText(String.format(Locale.US, "%.1fx", orbitSensitivity));
        sensVal.setTextSize(11.5f);
        sensVal.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        sensVal.setTextColor(Color.parseColor("#E6E6E6"));
        sensVal.setPadding(dp(8), 0, dp(8), 0);
        sensCtrls.addView(sensVal);
        sensCtrls.addView(makeWinIconCtrl("plus", v -> {
            orbitSensitivity = Math.min(2.4f, Math.round((orbitSensitivity + 0.2f) * 10f) / 10f);
            if (glView != null) glView.setOrbitSensitivity(orbitSensitivity);
            saveStudioPrefs();
            showSettingsModal();
        }));
        sensRow.addView(sensCtrls);
        body.addView(sensRow);

        LinearLayout invRow = makeSettingsRow("Invert Orbit Y", "Flip vertical pitch drag");
        invRow.addView(makeStudioToggleChip(invertOrbitY ? "ON" : "OFF", invertOrbitY, v -> {
            invertOrbitY = !invertOrbitY;
            if (glView != null) glView.setInvertOrbitY(invertOrbitY);
            saveStudioPrefs();
            showSettingsModal();
        }));
        body.addView(invRow);

        LinearLayout shadeRow = makeSettingsRow("Shading Mode", "Solid / MatCap / Wire / X-Ray");
        body.addView(shadeRow);
        LinearLayout shadeChips = new LinearLayout(this);
        shadeChips.setOrientation(LinearLayout.HORIZONTAL);
        String[] shadeNames = {"Solid", "MatCap", "Wire", "X-Ray"};
        String[] shadeActions = {"shade_mode_solid", "shade_mode_matcap", "shade_mode_wire", "shade_mode_xray"};
        for (int i = 0; i < shadeNames.length; i++) {
            final int idx = i;
            TextView sc = makeStudioToggleChip(shadeNames[i], defaultShadingIdx == idx, v -> {
                defaultShadingIdx = idx;
                saveStudioPrefs();
                dispatchAndNotify(shadeActions[idx]);
                showSettingsModal();
            });
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            if (i > 0) slp.leftMargin = dp(4);
            shadeChips.addView(sc, slp);
        }
        body.addView(shadeChips);

        body.addView(makeSettingsDivider());

        // --- IMPORT & PROJECTS ---
        body.addView(makePanelSectionLabel("3D IMPORT & PROJECTS"));

        LinearLayout fitRow = makeSettingsRow("Auto-Fit Imported Models", "Normalize scale & rest on floor");
        fitRow.addView(makeStudioToggleChip(autoFitImports ? "ON" : "OFF", autoFitImports, v -> {
            autoFitImports = !autoFitImports;
            saveStudioPrefs();
            showSettingsModal();
        }));
        body.addView(fitRow);

        LinearLayout saveRow = makeSettingsRow("Auto-Save Projects", "Save scene when switching");
        saveRow.addView(makeStudioToggleChip(autoSaveProjects ? "ON" : "OFF", autoSaveProjects, v -> {
            autoSaveProjects = !autoSaveProjects;
            saveStudioPrefs();
            showSettingsModal();
        }));
        body.addView(saveRow);

        TextView fmtInfo = new TextView(this);
        fmtInfo.setText("Formats: .obj  .glb  .gltf  .fbx  .stl  .ply  .dae  .off  .usda");
        fmtInfo.setTextSize(10f);
        fmtInfo.setTypeface(Typeface.MONOSPACE);
        fmtInfo.setTextColor(Color.parseColor("#888888"));
        fmtInfo.setPadding(0, dp(4), 0, dp(4));
        body.addView(fmtInfo);

        body.addView(makeSettingsDivider());

        // --- MCP & REMOTE TUNNEL ---
        body.addView(makePanelSectionLabel("MCP & REMOTE TUNNEL"));

        LinearLayout mcpRow = makeSettingsRow("Remote MCP Tunnel", mcpStatusText);
        mcpRow.addView(makeStudioToggleChip("Configure", mcpRemoteEnabled || mcpLocalEnabled, v -> showMcpTunnelModal()));
        body.addView(mcpRow);

        body.addView(makeSettingsDivider());

        // --- ENGINE ---
        body.addView(makePanelSectionLabel("ENGINE"));
        TextView engInfo = new TextView(this);
        String backend = "wgpu Vulkan / GLES3";
        try {
            String info = NativeBridge.wgpuBackendInfo();
            if (info != null && !info.trim().isEmpty()) backend = info.trim();
        } catch (Exception ignored) {}
        engInfo.setText("ForgeMesh Studio v6.0.0  •  " + backend);
        engInfo.setTextSize(10.5f);
        engInfo.setTypeface(Typeface.MONOSPACE);
        engInfo.setTextColor(Color.parseColor("#9C9C9C"));
        engInfo.setPadding(0, dp(2), 0, dp(6));
        body.addView(engInfo);

        scroll.addView(body);
        LinearLayout.LayoutParams scrollLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(250));
        scrollLp.topMargin = dp(6);
        scrollLp.bottomMargin = dp(10);
        card.addView(scroll, scrollLp);

        // Footer buttons: Reset Defaults + Done
        LinearLayout btnRow = new LinearLayout(this);
        btnRow.setOrientation(LinearLayout.HORIZONTAL);
        btnRow.setGravity(Gravity.END);

        TextView resetBtn = makeStudioToggleChip("Reset Defaults", false, v -> {
            materialYouEnabled = false;
            showStatsHud = true;
            autoFitImports = true;
            autoSaveProjects = true;
            orbitSensitivity = 1.0f;
            invertOrbitY = false;
            defaultShadingIdx = 0;
            if (glView != null) glView.setOrbitSensitivity(orbitSensitivity);
            if (glView != null) glView.setInvertOrbitY(invertOrbitY);
            if (statsBadge != null) statsBadge.setVisibility(View.VISIBLE);
            saveStudioPrefs();
            applyThemeLive();
            showStudioToast("Settings reset to defaults");
            showSettingsModal();
        });
        btnRow.addView(resetBtn);

        TextView doneBtn = makeStudioToggleChip("Done", true, v -> dismissModal());
        LinearLayout.LayoutParams doneLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        doneLp.leftMargin = dp(8);
        btnRow.addView(doneBtn, doneLp);
        card.addView(btnRow);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
            dp(360), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
        modalOverlay.bringToFront();
    }

    private void copyTextToClipboard(String label, String text) {
        try {
            ClipboardManager cm = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            if (cm != null) {
                cm.setPrimaryClip(ClipData.newPlainText(label, text));
                showStudioToast("Copied: " + text);
            }
        } catch (Exception e) {
            showStudioToast("Copy failed: " + e.getMessage());
        }
    }

    private void showMcpTunnelModal() {
        dismissPopovers();
        dismissModal();

        LinearLayout card = makeModalCard("MCP Tunnel");

        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(0, dp(4), 0, dp(8));

        // Status Pill
        TextView statusPill = new TextView(this);
        statusPill.setText("STATUS: " + mcpStatusText);
        statusPill.setTextSize(10.5f);
        statusPill.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        boolean active = mcpRemoteEnabled || mcpLocalEnabled;
        statusPill.setTextColor(active ? Color.parseColor("#ECECEC") : Color.parseColor("#8C8C8C"));
        statusPill.setPadding(dp(10), dp(6), dp(10), dp(6));
        GradientDrawable pillBg = new GradientDrawable();
        pillBg.setCornerRadius(dp(6));
        pillBg.setColor(active ? Color.parseColor("#2E2E2E") : Color.parseColor("#1D1D1D"));
        pillBg.setStroke(dp(1), active ? Color.parseColor("#7A7A7A") : Color.parseColor("#3E3E3E"));
        statusPill.setBackground(pillBg);
        LinearLayout.LayoutParams pillLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        pillLp.bottomMargin = dp(8);
        body.addView(statusPill, pillLp);

        // Remote Tunnel Toggle
        LinearLayout remoteRow = makeSettingsRow("Remote Cloudflare Tunnel", "Expose MCP over HTTPS token URL");
        remoteRow.addView(makeStudioToggleChip(mcpRemoteEnabled ? "ON" : "OFF", mcpRemoteEnabled, v -> {
            mcpRemoteEnabled = !mcpRemoteEnabled;
            saveStudioPrefs();
            mcpBridge.configure(mcpWorkerUrl, mcpToken, mcpRemoteEnabled, mcpLocalEnabled);
            showMcpTunnelModal();
        }));
        body.addView(remoteRow);

        // Local Loopback Toggle
        LinearLayout localRow = makeSettingsRow("Local MCP Server", "127.0.0.1:" + McpBridgeService.LOCAL_MCP_PORT + " (Termux / ADB)");
        localRow.addView(makeStudioToggleChip(mcpLocalEnabled ? "ON" : "OFF", mcpLocalEnabled, v -> {
            mcpLocalEnabled = !mcpLocalEnabled;
            saveStudioPrefs();
            mcpBridge.configure(mcpWorkerUrl, mcpToken, mcpRemoteEnabled, mcpLocalEnabled);
            showMcpTunnelModal();
        }));
        body.addView(localRow);

        // Watch AI Live (1-by-1 Showcase Mode)
        LinearLayout watchRow = makeSettingsRow("Watch AI Live (1-by-1)", "Animate gizmo, tween transforms & pace batch steps");
        watchRow.addView(makeStudioToggleChip(mcpLiveWatch ? "ON" : "OFF", mcpLiveWatch, v -> {
            mcpLiveWatch = !mcpLiveWatch;
            saveStudioPrefs();
            mcpBridge.setLiveWatch(mcpLiveWatch, mcpLiveStepMs);
            NativeBridge.execJson("{\"cmd\":\"set_ai_watch\",\"enabled\":" + mcpLiveWatch + "}");
            showMcpTunnelModal();
        }));
        body.addView(watchRow);

        if (mcpLiveWatch) {
            LinearLayout spdRow = new LinearLayout(this);
            spdRow.setOrientation(LinearLayout.HORIZONTAL);
            spdRow.setPadding(0, dp(2), 0, dp(6));
            String[] spdLabels = { "Fast 120ms", "Normal 220ms", "Slow 380ms" };
            int[] spdVals = { 120, 220, 380 };
            for (int si = 0; si < spdLabels.length; si++) {
                final int msVal = spdVals[si];
                TextView sc = makeStudioToggleChip(spdLabels[si], mcpLiveStepMs == msVal, v -> {
                    mcpLiveStepMs = msVal;
                    saveStudioPrefs();
                    mcpBridge.setLiveWatch(mcpLiveWatch, mcpLiveStepMs);
                    showMcpTunnelModal();
                });
                LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
                if (si > 0) slp.leftMargin = dp(6);
                spdRow.addView(sc, slp);
            }
            body.addView(spdRow);
        }

        body.addView(makeSettingsDivider());
        body.addView(makePanelSectionLabel("YOUR MCP TUNNEL LINK"));

        // Built-in MCP Tunnel URL box (tap to copy)
        String fullUrl = McpBridgeService.DEFAULT_WORKER_BASE + "/" + mcpToken;
        TextView urlBox = new TextView(this);
        urlBox.setText(fullUrl);
        urlBox.setTextSize(10.5f);
        urlBox.setTypeface(Typeface.MONOSPACE);
        urlBox.setTextColor(Color.parseColor("#ECECEC"));
        urlBox.setPadding(dp(10), dp(8), dp(10), dp(8));
        GradientDrawable boxBg = new GradientDrawable();
        boxBg.setCornerRadius(dp(6));
        boxBg.setColor(Color.parseColor("#161616"));
        boxBg.setStroke(dp(1), Color.parseColor("#4A4A4A"));
        urlBox.setBackground(boxBg);
        urlBox.setOnClickListener(v -> copyTextToClipboard("ForgeMesh MCP URL", fullUrl));
        LinearLayout.LayoutParams boxLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        boxLp.topMargin = dp(4);
        boxLp.bottomMargin = dp(8);
        body.addView(urlBox, boxLp);

        // Action chips row 1: Copy MCP Link + New Token
        LinearLayout actRow = new LinearLayout(this);
        actRow.setOrientation(LinearLayout.HORIZONTAL);

        TextView copyBtn = makeStudioToggleChip("Copy MCP Link", true, v ->
            copyTextToClipboard("ForgeMesh MCP URL", fullUrl));
        actRow.addView(copyBtn);

        TextView regenBtn = makeStudioToggleChip("New Token", false, v -> {
            mcpToken = McpBridgeService.generateToken();
            saveStudioPrefs();
            mcpBridge.configure(McpBridgeService.DEFAULT_WORKER_BASE, mcpToken, mcpRemoteEnabled, mcpLocalEnabled);
            showStudioToast("Generated new MCP token");
            showMcpTunnelModal();
        });
        LinearLayout.LayoutParams rgLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rgLp.leftMargin = dp(8);
        actRow.addView(regenBtn, rgLp);
        body.addView(actRow);

        // Action chips row 2: Copy Connect Code (Token) + ChatGPT OpenAPI Schema
        LinearLayout actRow2 = new LinearLayout(this);
        actRow2.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams r2Lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        r2Lp.topMargin = dp(6);

        TextView copyCodeBtn = makeStudioToggleChip("Copy Token", false, v ->
            copyTextToClipboard("ForgeMesh Connect Code", mcpToken));
        actRow2.addView(copyCodeBtn);

        String openApiUrl = McpBridgeService.DEFAULT_WORKER_BASE + "/api/gpt/openapi.json";
        TextView copyGptBtn = makeStudioToggleChip("ChatGPT OpenAPI", false, v ->
            copyTextToClipboard("ForgeMesh ChatGPT OpenAPI", openApiUrl));
        LinearLayout.LayoutParams gLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        gLp.leftMargin = dp(8);
        actRow2.addView(copyGptBtn, gLp);
        body.addView(actRow2, r2Lp);

        // Recent Activity Log
        body.addView(makeSettingsDivider());
        body.addView(makePanelSectionLabel("RECENT MCP ACTIVITY"));
        java.util.List<String> logs = mcpBridge != null ? mcpBridge.getRecentLogs() : java.util.Collections.emptyList();
        TextView logTv = new TextView(this);
        if (logs.isEmpty()) {
            logTv.setText("No MCP traffic yet. Toggle Remote Tunnel ON and connect your MCP client.");
        } else {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < Math.min(5, logs.size()); i++) {
                if (i > 0) sb.append("\n");
                sb.append(logs.get(i));
            }
            logTv.setText(sb.toString());
        }
        logTv.setTextSize(10f);
        logTv.setTypeface(Typeface.MONOSPACE);
        logTv.setTextColor(Color.parseColor("#9A9A9A"));
        logTv.setPadding(0, dp(2), 0, dp(4));
        body.addView(logTv);

        scroll.addView(body);
        LinearLayout.LayoutParams scrollLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(255));
        scrollLp.topMargin = dp(6);
        scrollLp.bottomMargin = dp(10);
        card.addView(scroll, scrollLp);

        // Footer: Back to Settings + Done
        LinearLayout btnRow = new LinearLayout(this);
        btnRow.setOrientation(LinearLayout.HORIZONTAL);
        btnRow.setGravity(Gravity.END);
        btnRow.addView(makeStudioToggleChip("Back to Settings", false, v -> showSettingsModal()));
        TextView doneBtn = makeStudioToggleChip("Done", true, v -> dismissModal());
        LinearLayout.LayoutParams dLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        dLp.leftMargin = dp(8);
        btnRow.addView(doneBtn, dLp);
        card.addView(btnRow);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
            dp(390), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
    }

    // ==================== ASSET MANAGER (v4.9.0: TEXTURES, MODELS, MATERIALS, PROJECTS) ====================

    private File getAssetSubDir(String sub) {
        File dir = new File(new File(getProjectsDir(), "assets"), sub);
        if (!dir.exists()) dir.mkdirs();
        return dir;
    }

    private static String sanitizeAssetFilename(String raw, String fallback) {
        if (raw == null || raw.trim().isEmpty()) return fallback;
        String clean = raw.trim().replaceAll("[^a-zA-Z0-9._-]", "_");
        return clean.isEmpty() ? fallback : clean;
    }

    private void cacheAssetBytes(String sub, String name, byte[] bytes) {
        if (bytes == null || bytes.length == 0) return;
        try {
            File out = new File(getAssetSubDir(sub), sanitizeAssetFilename(name, "asset.bin"));
            try (FileOutputStream fos = new FileOutputStream(out)) {
                fos.write(bytes);
            }
        } catch (Exception ignored) {}
    }

    private File saveBitmapToAssetTextures(Bitmap bmp, String filename) {
        try {
            File out = new File(getAssetSubDir("textures"), sanitizeAssetFilename(filename, "texture.png"));
            try (FileOutputStream fos = new FileOutputStream(out)) {
                bmp.compress(Bitmap.CompressFormat.PNG, 95, fos);
            }
            return out;
        } catch (Exception ignored) {
            return null;
        }
    }

    // =========================================================================
    // BLENDER TEXTURE SETTINGS & TOOLS SUITE — ALL 10 CATEGORIES (v6.0.0)
    // =========================================================================

    private void addTexChipGrid(LinearLayout parent, String[] labels, String[] values, String activeVal, java.util.function.Consumer<String> onPick) {
        int cols = 3;
        for (int i = 0; i < labels.length; i += cols) {
            LinearLayout row = new LinearLayout(this);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setPadding(0, dp(2), 0, dp(2));
            for (int c = 0; c < cols && (i + c) < labels.length; c++) {
                final int idx = i + c;
                boolean on = activeVal != null && activeVal.equalsIgnoreCase(values[idx]);
                TextView chip = makeStudioToggleChip(labels[idx], on, v -> onPick.accept(values[idx]));
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
                if (c > 0) lp.leftMargin = dp(3);
                row.addView(chip, lp);
            }
            parent.addView(row);
        }
    }

    private void addTexSlider(LinearLayout parent, String label, float curVal, float minVal, float maxVal, String fmt, java.util.function.Consumer<Float> onCommit) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(2), 0, dp(2));

        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(9.5f);
        tv.setTextColor(Color.parseColor("#B0B4BC"));
        row.addView(tv, new LinearLayout.LayoutParams(dp(64), ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView valTv = new TextView(this);
        valTv.setText(String.format(Locale.US, fmt, curVal));
        valTv.setTextSize(9.5f);
        valTv.setTextColor(Color.parseColor("#E6E8EC"));
        valTv.setGravity(Gravity.END);

        SeekBar sb = new SeekBar(this);
        sb.setMax(100);
        int prog = Math.round(((curVal - minVal) / Math.max(1e-4f, maxVal - minVal)) * 100f);
        sb.setProgress(Math.max(0, Math.min(100, prog)));
        sb.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override public void onProgressChanged(SeekBar seekBar, int p, boolean fromUser) {
                if (fromUser) {
                    float v = minVal + (p / 100f) * (maxVal - minVal);
                    valTv.setText(String.format(Locale.US, fmt, v));
                }
            }
            @Override public void onStartTrackingTouch(SeekBar seekBar) {}
            @Override public void onStopTrackingTouch(SeekBar seekBar) {
                float v = minVal + (seekBar.getProgress() / 100f) * (maxVal - minVal);
                onCommit.accept(v);
            }
        });
        row.addView(sb, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        row.addView(valTv, new LinearLayout.LayoutParams(dp(40), ViewGroup.LayoutParams.WRAP_CONTENT));
        parent.addView(row);
    }

    private void saveObjectTextureToAssets(long selId, boolean unpack) {
        try {
            if (unpack) {
                NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"texture_image_op\",\"id\":%d,\"op\":\"unpack\"}", selId));
            }
            String raw = NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"texture_image_op\",\"id\":%d,\"op\":\"export_rgb\"}", selId));
            JSONObject jo = new JSONObject(raw);
            if (!jo.optBoolean("ok", false)) {
                showStudioToast("Save failed: " + jo.optString("error", "unknown"));
                return;
            }
            int w = jo.optInt("width", 64);
            int h = jo.optInt("height", 64);
            String imgName = jo.optString("image_name", "tex_" + selId);
            byte[] rgb = Base64.decode(jo.optString("rgb_b64", ""), Base64.DEFAULT);
            if (rgb.length < w * h * 3) {
                showStudioToast("Invalid texture buffer");
                return;
            }
            int[] pixels = new int[w * h];
            for (int i = 0; i < w * h; i++) {
                int r = rgb[i * 3] & 0xFF;
                int g = rgb[i * 3 + 1] & 0xFF;
                int b = rgb[i * 3 + 2] & 0xFF;
                pixels[i] = 0xFF000000 | (r << 16) | (g << 8) | b;
            }
            Bitmap bmp = Bitmap.createBitmap(pixels, w, h, Bitmap.Config.ARGB_8888);
            String fname = sanitizeAssetFilename(imgName + ".png", "tex_" + selId + ".png");
            File saved = saveBitmapToAssetTextures(bmp, fname);
            bmp.recycle();
            if (saved != null) {
                lastTextureFiles.put(selId, saved);
                showStudioToast((unpack ? "Unpacked " : "Saved ") + saved.getName() + " (" + w + "x" + h + ")");
            } else {
                showStudioToast("Could not write PNG to Assets");
            }
            refreshSceneUi();
        } catch (Exception e) {
            showStudioToast("Save texture error: " + e.getMessage());
        }
    }

    private void reloadObjectTexture(long selId) {
        File f = lastTextureFiles.get(selId);
        if (f == null || !f.exists()) {
            showStudioToast("No previous image file to reload — use Open Image");
            return;
        }
        Bitmap bmp = BitmapFactory.decodeFile(f.getAbsolutePath());
        if (bmp != null) {
            applyTextureBitmapToObject(bmp, selId, f.getName());
            bmp.recycle();
        } else {
            showStudioToast("Failed to decode " + f.getName());
        }
    }

    private void buildBlenderTextureSuite(LinearLayout parent, long selId, boolean hasTex, double cr, double cg, double cb) {
        JSONObject ts = new JSONObject();
        try {
            String raw = NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"texture_get_settings\",\"id\":%d}", selId));
            if (raw != null && raw.startsWith("{")) ts = new JSONObject(raw);
        } catch (Exception ignored) {}

        int tw = ts.optInt("width", 64);
        int th = ts.optInt("height", 64);
        String imgName = ts.optString("image_name", "Untitled");
        boolean packed = ts.optBoolean("packed", true);

        TextView texHdr = new TextView(this);
        texHdr.setText(hasTex
            ? String.format(Locale.US, "TEXTURE • %s (%dx%d%s)", imgName, tw, th, packed ? " • Packed" : "")
            : "TEXTURE SUITE (BLENDER 10-TAB)");
        texHdr.setTextSize(9.5f);
        texHdr.setTextColor(hasTex ? Color.parseColor("#6CE6A0") : Color.parseColor("#9BA0A8"));
        texHdr.setPadding(0, dp(8), 0, dp(4));
        parent.addView(texHdr);

        String[] tabNames = {"Map", "Coord", "Image", "UV", "Filter", "Xform", "Mat", "Ops", "Nodes", "View"};
        HorizontalScrollView hsv = new HorizontalScrollView(this);
        hsv.setHorizontalScrollBarEnabled(false);
        LinearLayout tabRow = new LinearLayout(this);
        tabRow.setOrientation(LinearLayout.HORIZONTAL);
        for (int i = 0; i < tabNames.length; i++) {
            final int tabIdx = i;
            TextView tChip = makeStudioToggleChip(tabNames[i], activeTextureTab == i, v -> {
                activeTextureTab = tabIdx;
                refreshSceneUi();
            });
            LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            if (i > 0) tlp.leftMargin = dp(3);
            tabRow.addView(tChip, tlp);
        }
        hsv.addView(tabRow);
        LinearLayout.LayoutParams hsvLp = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        hsvLp.bottomMargin = dp(4);
        parent.addView(hsv, hsvLp);

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(dp(4), dp(4), dp(4), dp(4));
        GradientDrawable bbg = new GradientDrawable();
        bbg.setColor(Color.parseColor("#181A1F"));
        bbg.setCornerRadius(dp(6));
        bbg.setStroke(dp(1), Color.parseColor("#2E323A"));
        body.setBackground(bbg);
        parent.addView(body);

        if (activeTextureTab == 0) {
            String wrap = ts.optString("wrap_mode", "repeat");
            addTexChipGrid(body,
                new String[]{"Repeat", "Tile", "Stretch", "Clip", "Extend", "Mirror"},
                new String[]{"repeat", "tile", "stretch", "clip", "extend", "mirror"},
                wrap,
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"wrap_mode\":\"%s\"}", selId, val)));

            boolean mapOn = ts.optBoolean("mapping_enabled", true);
            boolean seamless = ts.optBoolean("seamless_tiling", false);
            LinearLayout togRow = new LinearLayout(this);
            togRow.setOrientation(LinearLayout.HORIZONTAL);
            togRow.setPadding(0, dp(3), 0, dp(3));
            TextView mChip = makeStudioToggleChip(mapOn ? "Mapping: ON" : "Mapping: OFF", mapOn, v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"mapping_enabled\":%b}", selId, !mapOn)));
            TextView sChip = makeStudioToggleChip(seamless ? "Seamless: ON" : "Seamless Tile", seamless, v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"seamless_tiling\":%b}", selId, !seamless)));
            togRow.addView(mChip, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            slp.leftMargin = dp(4);
            togRow.addView(sChip, slp);
            body.addView(togRow);

            JSONArray off = ts.optJSONArray("offset");
            JSONArray scl = ts.optJSONArray("scale");
            JSONArray til = ts.optJSONArray("tiling");
            JSONArray trn = ts.optJSONArray("translation");
            float offU = off != null ? (float) off.optDouble(0, 0.0) : 0f;
            float offV = off != null ? (float) off.optDouble(1, 0.0) : 0f;
            float rotD = (float) ts.optDouble("rotation_deg", 0.0);
            float sclU = scl != null ? (float) scl.optDouble(0, 1.0) : 1f;
            float sclV = scl != null ? (float) scl.optDouble(1, 1.0) : 1f;
            float tilU = til != null ? (float) til.optDouble(0, 1.0) : 1f;
            float tilV = til != null ? (float) til.optDouble(1, 1.0) : 1f;
            float trnX = trn != null ? (float) trn.optDouble(0, 0.0) : 0f;

            addTexSlider(body, "Offset U", offU, -2f, 2f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"offset_u\":%.3f}", selId, v)));
            addTexSlider(body, "Offset V", offV, -2f, 2f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"offset_v\":%.3f}", selId, v)));
            addTexSlider(body, "Rotation", rotD, -180f, 180f, "%.0f°", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"rotation_deg\":%.2f}", selId, v)));
            addTexSlider(body, "Scale U", sclU, 0.1f, 8f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"scale_u\":%.3f}", selId, v)));
            addTexSlider(body, "Scale V", sclV, 0.1f, 8f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"scale_v\":%.3f}", selId, v)));
            addTexSlider(body, "Tiling U", tilU, 1f, 12f, "%.1fx", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"tiling_u\":%.3f}", selId, v)));
            addTexSlider(body, "Tiling V", tilV, 1f, 12f, "%.1fx", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"tiling_v\":%.3f}", selId, v)));
            addTexSlider(body, "Translate", trnX, -2f, 2f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"translation\":[%.3f,0.0,0.0]}", selId, v)));
        } else if (activeTextureTab == 1) {
            String coord = ts.optString("coord_mode", "uv");
            addTexChipGrid(body,
                new String[]{"UV", "Generated", "Object", "Camera", "Window", "Normal", "Reflection", "Position", "Geometry"},
                new String[]{"uv", "generated", "object", "camera", "window", "normal", "reflection", "position", "geometry"},
                coord,
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"coord_mode\":\"%s\"}", selId, val)));
        } else if (activeTextureTab == 2) {
            TextView pLbl = new TextView(this); pLbl.setText("Projection"); pLbl.setTextSize(9f); pLbl.setTextColor(Color.parseColor("#8C929C")); body.addView(pLbl);
            addTexChipGrid(body,
                new String[]{"Flat", "Box", "Sphere", "Tube"},
                new String[]{"flat", "box", "sphere", "tube"},
                ts.optString("projection", "flat"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"projection\":\"%s\"}", selId, val)));

            TextView iLbl = new TextView(this); iLbl.setText("Interpolation"); iLbl.setTextSize(9f); iLbl.setTextColor(Color.parseColor("#8C929C")); iLbl.setPadding(0, dp(4), 0, 0); body.addView(iLbl);
            addTexChipGrid(body,
                new String[]{"Linear", "Closest", "Cubic"},
                new String[]{"linear", "closest", "cubic"},
                ts.optString("interpolation", "linear"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"interpolation\":\"%s\"}", selId, val)));

            TextView cLbl = new TextView(this); cLbl.setText("Color Space"); cLbl.setTextSize(9f); cLbl.setTextColor(Color.parseColor("#8C929C")); cLbl.setPadding(0, dp(4), 0, 0); body.addView(cLbl);
            addTexChipGrid(body,
                new String[]{"sRGB", "Non-Color", "Linear"},
                new String[]{"srgb", "non_color", "linear"},
                ts.optString("color_space", "srgb"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"color_space\":\"%s\"}", selId, val)));
        } else if (activeTextureTab == 3) {
            int seams = ts.optInt("seam_count", 0);
            int pins = ts.optInt("pinned_count", 0);
            TextView uvInfo = new TextView(this);
            uvInfo.setText(String.format(Locale.US, "Seams: %d  •  Pinned UVs: %d", seams, pins));
            uvInfo.setTextSize(9f);
            uvInfo.setTextColor(Color.parseColor("#8C929C"));
            uvInfo.setPadding(0, 0, 0, dp(3));
            body.addView(uvInfo);

            addTexChipGrid(body,
                new String[]{
                    "Unwrap", "Smart UV", "Cube Proj",
                    "Cylinder", "Sphere", "Proj View",
                    "Pack Isl.", "Avg Scale", "Min Stretch",
                    "Pin", "Unpin", "Stitch",
                    "Mark Seam", "Clear Seam", "Reset UV",
                    "Align U", "Align V", "Align Ctr",
                    "Mirror U", "Mirror V"
                },
                new String[]{
                    "unwrap", "smart_project", "cube_project",
                    "cylinder_project", "sphere_project", "project_from_view",
                    "pack_islands", "average_islands_scale", "minimize_stretch",
                    "pin", "unpin", "stitch",
                    "mark_seam", "clear_seam", "reset",
                    "align_u", "align_v", "align_center",
                    "mirror_u", "mirror_v"
                },
                null,
                op -> {
                    String r = NativeBridge.execJson(String.format(Locale.US, "{\"cmd\":\"uv_edit\",\"id\":%d,\"op\":\"%s\"}", selId, op));
                    if (glView != null) glView.reloadMesh();
                    refreshSceneUi();
                    try {
                        JSONObject jo = new JSONObject(r);
                        if (jo.has("message")) showStudioToast(jo.getString("message"));
                    } catch (Exception ignored) {}
                });
        } else if (activeTextureTab == 4) {
            boolean mip = ts.optBoolean("mipmap", true);
            int aniso = ts.optInt("anisotropic", 4);
            float fSize = (float) ts.optDouble("filter_size", 1.0);
            int res = ts.optInt("resolution", 256);
            int bDepth = ts.optInt("bit_depth", 8);

            LinearLayout mipRow = new LinearLayout(this);
            mipRow.setOrientation(LinearLayout.HORIZONTAL);
            TextView mipChip = makeStudioToggleChip(mip ? "Mipmap: ON" : "Mipmap: OFF", mip, v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"mipmap\":%b}", selId, !mip)));
            mipRow.addView(mipChip, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
            body.addView(mipRow);

            addTexSlider(body, "Filter Size", fSize, 0.1f, 4.0f, "%.2f", v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"filter_size\":%.2f}", selId, v)));

            TextView aLbl = new TextView(this); aLbl.setText("Anisotropic Filtering"); aLbl.setTextSize(9f); aLbl.setTextColor(Color.parseColor("#8C929C")); body.addView(aLbl);
            addTexChipGrid(body, new String[]{"1x", "2x", "4x", "8x", "16x"}, new String[]{"1", "2", "4", "8", "16"}, String.valueOf(aniso),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"anisotropic\":%s}", selId, val)));

            TextView rLbl = new TextView(this); rLbl.setText("Image Resolution & Bit Depth"); rLbl.setTextSize(9f); rLbl.setTextColor(Color.parseColor("#8C929C")); rLbl.setPadding(0, dp(3), 0, 0); body.addView(rLbl);
            addTexChipGrid(body, new String[]{"64px", "128px", "256px", "512px"}, new String[]{"64", "128", "256", "512"}, String.valueOf(res),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"resolution\":%s}", selId, val)));
            addTexChipGrid(body, new String[]{"8-bit", "16-bit", "32-bit"}, new String[]{"8", "16", "32"}, String.valueOf(bDepth),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"bit_depth\":%s}", selId, val)));

            TextView alLbl = new TextView(this); alLbl.setText("Alpha / Compression / Filtering"); alLbl.setTextSize(9f); alLbl.setTextColor(Color.parseColor("#8C929C")); alLbl.setPadding(0, dp(3), 0, 0); body.addView(alLbl);
            addTexChipGrid(body, new String[]{"Straight", "Premult", "Packed", "No Alpha"}, new String[]{"straight", "premultiplied", "channel_packed", "none"}, ts.optString("alpha_mode", "straight"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"alpha_mode\":\"%s\"}", selId, val)));
            addTexChipGrid(body, new String[]{"No Comp", "ETC2", "ASTC", "BC7"}, new String[]{"none", "etc2", "astc", "bc7"}, ts.optString("compression", "none"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"compression\":\"%s\"}", selId, val)));
            addTexChipGrid(body, new String[]{"Linear", "Nearest", "Trilinear", "Aniso"}, new String[]{"linear", "nearest", "trilinear", "anisotropic"}, ts.optString("filtering", "linear"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"filtering\":\"%s\"}", selId, val)));
        } else if (activeTextureTab == 5) {
            JSONArray loc = ts.optJSONArray("location");
            JSONArray rot3 = ts.optJSONArray("rotation_xyz");
            JSONArray tscl = ts.optJSONArray("transform_scale");
            JSONArray piv = ts.optJSONArray("pivot");
            float lx = loc != null ? (float) loc.optDouble(0, 0.0) : 0f;
            float ly = loc != null ? (float) loc.optDouble(1, 0.0) : 0f;
            float rz = rot3 != null ? (float) rot3.optDouble(2, 0.0) : 0f;
            float sx = tscl != null ? (float) tscl.optDouble(0, 1.0) : 1f;
            float sy = tscl != null ? (float) tscl.optDouble(1, 1.0) : 1f;
            float pu = piv != null ? (float) piv.optDouble(0, 0.5) : 0.5f;
            float pv = piv != null ? (float) piv.optDouble(1, 0.5) : 0.5f;

            addTexSlider(body, "Location X", lx, -2f, 2f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"loc_x\":%.3f}", selId, v)));
            addTexSlider(body, "Location Y", ly, -2f, 2f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"loc_y\":%.3f}", selId, v)));
            addTexSlider(body, "Rotation Z", rz, -180f, 180f, "%.0f°", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"rot_z\":%.2f}", selId, v)));
            addTexSlider(body, "Scale X", sx, 0.1f, 8f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"transform_scale\":[%.3f,%.3f,1.0]}", selId, v, sy)));
            addTexSlider(body, "Scale Y", sy, 0.1f, 8f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"transform_scale\":[%.3f,%.3f,1.0]}", selId, sx, v)));
            addTexSlider(body, "Pivot U", pu, 0f, 1f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"pivot_u\":%.3f}", selId, v)));
            addTexSlider(body, "Pivot V", pv, 0f, 1f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"pivot_v\":%.3f}", selId, v)));

            TextView mtLbl = new TextView(this); mtLbl.setText("Mapping Type"); mtLbl.setTextSize(9f); mtLbl.setTextColor(Color.parseColor("#8C929C")); mtLbl.setPadding(0, dp(3), 0, 0); body.addView(mtLbl);
            addTexChipGrid(body, new String[]{"Point", "Texture", "Vector", "Normal"}, new String[]{"point", "texture", "vector", "normal"}, ts.optString("mapping_type", "point"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"mapping_type\":\"%s\"}", selId, val)));

            TextView toLbl = new TextView(this); toLbl.setText("Transform Orientation"); toLbl.setTextSize(9f); toLbl.setTextColor(Color.parseColor("#8C929C")); toLbl.setPadding(0, dp(3), 0, 0); body.addView(toLbl);
            addTexChipGrid(body, new String[]{"Local", "Global", "Normal", "View"}, new String[]{"local", "global", "normal", "view"}, ts.optString("transform_orientation", "local"),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"transform_orientation\":\"%s\"}", selId, val)));
        } else if (activeTextureTab == 6) {
            String activeCh = ts.optString("active_channel", "base_color");
            addTexChipGrid(body,
                new String[]{"Base Color", "Roughness", "Metallic", "Normal", "Bump", "Displace", "Alpha", "Emission", "AO", "Height", "Specular"},
                new String[]{"base_color", "roughness", "metallic", "normal", "bump", "displacement", "alpha", "emission", "ao", "height", "specular"},
                activeCh,
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"active_channel\":\"%s\"}", selId, val)));

            String key = activeCh + "_strength";
            float chMin = "displacement".equals(activeCh) ? -1f : 0f;
            float chMax = ("normal".equals(activeCh) || "bump".equals(activeCh) || "displacement".equals(activeCh) || "emission".equals(activeCh) || "height".equals(activeCh)) ? 2f : 1f;
            float chVal = (float) ts.optDouble(key, "base_color".equals(activeCh) ? 1.0 : ("specular".equals(activeCh) ? 0.5 : 0.0));
            addTexSlider(body, "Strength", chVal, chMin, chMax, "%.2f", v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"%s\":%.3f}", selId, key, v)));
        } else if (activeTextureTab == 7) {
            addTexChipGrid(body,
                new String[]{
                    "New Image", "Open Image", "Save Image",
                    "Pack Img", "Unpack Img", "Reload Img",
                    "Replace", "Gen UV Grid", "Gen Color",
                    "Resize 128", "Resize 256", "Resize 512",
                    "Flip H", "Flip V", "Rotate CW",
                    "Rotate CCW", "Invert RGB", "To Gray",
                    "To Normal", "To Height", "Clear Tex"
                },
                new String[]{
                    "new", "open", "save",
                    "pack", "unpack", "reload",
                    "replace", "generate_uv_grid", "generate_color_grid",
                    "resize_128", "resize_256", "resize_512",
                    "flip_h", "flip_v", "rotate_cw",
                    "rotate_ccw", "invert", "convert_grayscale",
                    "convert_normal", "convert_height", "clear"
                },
                null,
                op -> {
                    if ("open".equals(op) || "replace".equals(op)) {
                        launchTexturePicker(selId);
                    } else if ("save".equals(op)) {
                        saveObjectTextureToAssets(selId, false);
                    } else if ("unpack".equals(op)) {
                        saveObjectTextureToAssets(selId, true);
                    } else if ("reload".equals(op)) {
                        reloadObjectTexture(selId);
                    } else if ("clear".equals(op)) {
                        execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"set_texture_image\",\"id\":%d,\"clear\":true}", selId));
                    } else if (op.startsWith("resize_")) {
                        String rSz = op.substring("resize_".length());
                        execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_image_op\",\"id\":%d,\"op\":\"resize\",\"resolution\":%s}", selId, rSz));
                    } else {
                        execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_image_op\",\"id\":%d,\"op\":\"%s\"}", selId, op));
                    }
                });
        } else if (activeTextureTab == 8) {
            String activeNode = ts.optString("active_node", "image");
            float nScale = (float) ts.optDouble("node_scale", 6.0);
            float nDetail = (float) ts.optDouble("node_detail", 4.0);
            float nDist = (float) ts.optDouble("node_distortion", 0.25);

            addTexChipGrid(body,
                new String[]{
                    "Image Tex", "Environment", "Noise",
                    "Voronoi", "Musgrave", "Gradient",
                    "Wave", "Checker", "Brick",
                    "White Noise", "Magic"
                },
                new String[]{
                    "image", "environment", "noise",
                    "voronoi", "musgrave", "gradient",
                    "wave", "checker", "brick",
                    "white_noise", "magic"
                },
                activeNode,
                node -> {
                    if ("image".equals(node)) {
                        launchTexturePicker(selId);
                    } else {
                        execJsonAndRefresh(String.format(Locale.US,
                            "{\"cmd\":\"texture_node\",\"id\":%d,\"node\":\"%s\",\"scale\":%.2f,\"detail\":%.2f,\"distortion\":%.2f,\"color_a\":[%.3f,%.3f,%.3f],\"color_b\":[0.14,0.16,0.22]}",
                            selId, node, nScale, nDetail, nDist, cr, cg, cb));
                    }
                });

            addTexSlider(body, "Scale", nScale, 1f, 32f, "%.1f", v -> execJsonAndRefresh(String.format(Locale.US,
                "{\"cmd\":\"texture_node\",\"id\":%d,\"node\":\"%s\",\"scale\":%.2f,\"detail\":%.2f,\"distortion\":%.2f}", selId, activeNode, v, nDetail, nDist)));
            addTexSlider(body, "Detail", nDetail, 1f, 6f, "%.1f", v -> execJsonAndRefresh(String.format(Locale.US,
                "{\"cmd\":\"texture_node\",\"id\":%d,\"node\":\"%s\",\"scale\":%.2f,\"detail\":%.2f,\"distortion\":%.2f}", selId, activeNode, nScale, v, nDist)));
            addTexSlider(body, "Distort", nDist, 0f, 3f, "%.2f", v -> execJsonAndRefresh(String.format(Locale.US,
                "{\"cmd\":\"texture_node\",\"id\":%d,\"node\":\"%s\",\"scale\":%.2f,\"detail\":%.2f,\"distortion\":%.2f}", selId, activeNode, nScale, nDetail, v)));
        } else {
            String prevMode = ts.optString("preview_mode", "material");
            int prevRes = ts.optInt("preview_resolution", 256);
            boolean uvOv = ts.optBoolean("uv_overlay", false);

            TextView pmLbl = new TextView(this); pmLbl.setText("Viewport Texture Display"); pmLbl.setTextSize(9f); pmLbl.setTextColor(Color.parseColor("#8C929C")); body.addView(pmLbl);
            addTexChipGrid(body,
                new String[]{"Texture", "Material", "Rendered"},
                new String[]{"texture", "material", "rendered"},
                prevMode,
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"preview_mode\":\"%s\"}", selId, val)));

            TextView prLbl = new TextView(this); prLbl.setText("Texture Resolution"); prLbl.setTextSize(9f); prLbl.setTextColor(Color.parseColor("#8C929C")); prLbl.setPadding(0, dp(3), 0, 0); body.addView(prLbl);
            addTexChipGrid(body,
                new String[]{"64px", "128px", "256px", "512px"},
                new String[]{"64", "128", "256", "512"},
                String.valueOf(prevRes),
                val -> execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"preview_resolution\":%s,\"resolution\":%s}", selId, val, val)));

            LinearLayout ovRow = new LinearLayout(this);
            ovRow.setOrientation(LinearLayout.HORIZONTAL);
            ovRow.setPadding(0, dp(4), 0, dp(2));
            TextView ovChip = makeStudioToggleChip(uvOv ? "UV Overlay: ON" : "UV Overlay: OFF", uvOv, v ->
                execJsonAndRefresh(String.format(Locale.US, "{\"cmd\":\"texture_update\",\"id\":%d,\"uv_overlay\":%b}", selId, !uvOv)));
            TextView chkChip = makeStudioToggleChip("UV Checker", false, v -> dispatchAndNotify("uv_checker"));
            ovRow.addView(ovChip, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
            LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            clp.leftMargin = dp(4);
            ovRow.addView(chkChip, clp);
            body.addView(ovRow);
        }
    }

    private void applyTextureBitmapToObject(Bitmap bmp, long objId, String label) {
        try {
            int maxDim = 256;
            int w = bmp.getWidth();
            int h = bmp.getHeight();
            Bitmap src = bmp;
            boolean created = false;
            if (w > maxDim || h > maxDim) {
                float scale = Math.min((float) maxDim / w, (float) maxDim / h);
                int nw = Math.max(1, Math.round(w * scale));
                int nh = Math.max(1, Math.round(h * scale));
                src = Bitmap.createScaledBitmap(bmp, nw, nh, true);
                created = (src != bmp);
                w = nw;
                h = nh;
            }
            int[] pixels = new int[w * h];
            src.getPixels(pixels, 0, w, 0, 0, w, h);
            if (created) src.recycle();
            byte[] rgb = new byte[w * h * 3];
            for (int i = 0; i < pixels.length; i++) {
                int p = pixels[i];
                rgb[i * 3] = (byte) ((p >> 16) & 0xFF);
                rgb[i * 3 + 1] = (byte) ((p >> 8) & 0xFF);
                rgb[i * 3 + 2] = (byte) (p & 0xFF);
            }
            String b64 = Base64.encodeToString(rgb, Base64.NO_WRAP);
            JSONObject cmd = new JSONObject();
            cmd.put("cmd", "set_texture_image");
            if (objId > 0) cmd.put("id", objId);
            cmd.put("width", w);
            cmd.put("height", h);
            cmd.put("rgb_b64", b64);
            String resStr = NativeBridge.execJson(cmd.toString());
            glView.reloadMesh();
            refreshSceneUi();
            if (resStr != null && resStr.contains("\"ok\":true")) {
                if (objId > 0) {
                    File savedRef = saveBitmapToAssetTextures(bmp, "obj_" + objId + "_tex.png");
                    if (savedRef != null) lastTextureFiles.put(objId, savedRef);
                }
                showStudioToast("Applied " + label + " (" + w + "x" + h + ")");
            } else {
                showStudioToast("Texture error: " + resStr);
            }
        } catch (Exception e) {
            showStudioToast("Texture failed: " + e.getMessage());
        }
    }

    private void importAssetTextureFromUri(Uri uri) {
        try (InputStream is = getContentResolver().openInputStream(uri)) {
            if (is == null) { showStudioToast("Cannot open image"); return; }
            Bitmap bmp = BitmapFactory.decodeStream(is);
            if (bmp == null) { showStudioToast("Unsupported image"); return; }
            String name = sanitizeAssetFilename(getDisplayNameFromUri(uri), "tex_" + System.currentTimeMillis() + ".png");
            if (!name.toLowerCase(Locale.US).endsWith(".png")) {
                int d = name.lastIndexOf('.');
                name = (d > 0 ? name.substring(0, d) : name) + ".png";
            }
            saveBitmapToAssetTextures(bmp, name);
            bmp.recycle();
            showStudioToast("Added texture: " + name);
            showAssetManagerModal(0);
        } catch (Exception e) {
            showStudioToast("Import texture failed: " + e.getMessage());
        }
    }

    private void importAssetModelFromUri(Uri uri) {
        String name = sanitizeAssetFilename(getDisplayNameFromUri(uri), "model_" + System.currentTimeMillis() + ".obj");
        try (InputStream is = getContentResolver().openInputStream(uri)) {
            if (is == null) { showStudioToast("Cannot open model"); return; }
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            int n;
            while ((n = is.read(buf)) > 0) bos.write(buf, 0, n);
            cacheAssetBytes("models", name, bos.toByteArray());
            showStudioToast("Saved model to Assets: " + name);
            showAssetManagerModal(1);
        } catch (Exception e) {
            showStudioToast("Import model failed: " + e.getMessage());
        }
    }

    private void appendModelFromAssetFile(File f) {
        try (FileInputStream fis = new FileInputStream(f)) {
            ByteArrayOutputStream bos = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            int n;
            while ((n = fis.read(buf)) > 0) bos.write(buf, 0, n);
            String msg = NativeBridge.importModel(f.getName(), bos.toByteArray(), autoFitImports);
            hasActiveSession = true;
            glView.reloadMesh();
            refreshSceneUi();
            dismissModal();
            showStudioToast(msg);
        } catch (Exception e) {
            showStudioToast("Add failed: " + e.getMessage());
        }
    }

    private void saveCurrentSceneToModelAssets() {
        String msg = NativeBridge.dispatchAction("export_glb");
        byte[] bytes = NativeBridge.getLastExportBytes();
        if (bytes == null || bytes.length == 0) {
            showStudioToast("Export failed: " + msg);
            return;
        }
        String fn = sanitizeAssetFilename(activeProjectName, "Asset") + "_" + (System.currentTimeMillis() % 10000) + ".glb";
        cacheAssetBytes("models", fn, bytes);
        showStudioToast("Saved to Models: " + fn);
        showAssetManagerModal(1);
    }

    private void saveSelectedMaterialPreset() {
        try {
            JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
            long selId = h.optLong("selected_id", 0);
            JSONArray objs = h.optJSONArray("objects");
            JSONObject sel = null;
            if (objs != null) {
                for (int i = 0; i < objs.length(); i++) {
                    JSONObject o = objs.getJSONObject(i);
                    if (o.optLong("id", 0) == selId) { sel = o; break; }
                }
            }
            if (sel == null) {
                showStudioToast("Select an object first");
                return;
            }
            String baseName = sanitizeAssetFilename(sel.optString("name", "Material"), "Material");
            JSONArray col = sel.optJSONArray("color");
            JSONArray em = sel.optJSONArray("emissive");
            JSONObject preset = new JSONObject();
            preset.put("name", baseName);
            preset.put("r", col != null ? col.optDouble(0, 0.8) : 0.8);
            preset.put("g", col != null ? col.optDouble(1, 0.8) : 0.8);
            preset.put("b", col != null ? col.optDouble(2, 0.8) : 0.8);
            preset.put("metallic", sel.optDouble("metallic", 0.0));
            preset.put("roughness", sel.optDouble("roughness", 0.45));
            if (em != null && em.length() >= 3) {
                preset.put("emissive", em);
            }
            File out = new File(getAssetSubDir("materials"), baseName + "_" + (System.currentTimeMillis() % 1000) + ".fmmat");
            try (FileOutputStream fos = new FileOutputStream(out)) {
                fos.write(preset.toString(2).getBytes(java.nio.charset.StandardCharsets.UTF_8));
            }
            showStudioToast("Saved material: " + baseName);
            showAssetManagerModal(2);
        } catch (Exception e) {
            showStudioToast("Save material failed: " + e.getMessage());
        }
    }

    private void applyMaterialPresetToSelected(String name, float r, float g, float b, float met, float rough, float er, float eg, float eb) {
        try {
            JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
            long selId = h.optLong("selected_id", 0);
            if (selId <= 0) {
                showStudioToast("Select an object first");
                return;
            }
            NativeBridge.setMaterial(selId, r, g, b, met, rough);
            JSONObject ex = new JSONObject();
            ex.put("cmd", "set_material_ex");
            ex.put("id", selId);
            ex.put("emissive", new JSONArray().put(er).put(eg).put(eb));
            NativeBridge.execJson(ex.toString());
            glView.reloadMesh();
            refreshSceneUi();
            showStudioToast("Applied material: " + name);
        } catch (Exception e) {
            showStudioToast("Apply material failed: " + e.getMessage());
        }
    }

    private static String formatBytesShort(long bytes) {
        if (bytes < 1024) return bytes + " B";
        if (bytes < 1024 * 1024) return String.format(Locale.US, "%.1f KB", bytes / 1024.0);
        return String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0));
    }

    private void showAssetRenameModal(File targetFile, int returnTab) {
        dismissModal();
        LinearLayout card = makeModalCard("Rename Asset");
        EditText et = new EditText(this);
        et.setText(targetFile.getName());
        et.setTextColor(Color.WHITE);
        et.setTextSize(12.5f);
        et.setTypeface(Typeface.MONOSPACE);
        et.setSingleLine(true);
        et.setPadding(dp(10), dp(8), dp(10), dp(8));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(Color.parseColor("#181818"));
        bg.setStroke(dp(1), Color.parseColor("#555555"));
        bg.setCornerRadius(dp(6));
        et.setBackground(bg);
        LinearLayout.LayoutParams elp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        elp.topMargin = dp(8);
        elp.bottomMargin = dp(12);
        card.addView(et, elp);

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.END);
        row.addView(makeStudioToggleChip("Cancel", false, v -> showAssetManagerModal(returnTab)));
        TextView ok = makeStudioToggleChip("Save", true, v -> {
            String next = sanitizeAssetFilename(et.getText().toString(), targetFile.getName());
            File dest = new File(targetFile.getParentFile(), next);
            if (targetFile.renameTo(dest)) {
                showStudioToast("Renamed -> " + next);
            } else {
                showStudioToast("Rename failed");
            }
            showAssetManagerModal(returnTab);
        });
        LinearLayout.LayoutParams olp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        olp.leftMargin = dp(8);
        row.addView(ok, olp);
        card.addView(row);

        modalOverlay.addView(card, new FrameLayout.LayoutParams(dp(340), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private LinearLayout makeAssetItemRow() {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(8), dp(7), dp(8), dp(7));
        GradientDrawable rbg = new GradientDrawable();
        rbg.setColor(Color.parseColor("#1B1B1B"));
        rbg.setStroke(dp(1), Color.parseColor("#353535"));
        rbg.setCornerRadius(dp(6));
        row.setBackground(rbg);
        LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rlp.bottomMargin = dp(6);
        row.setLayoutParams(rlp);
        return row;
    }

    private TextView makeMiniActionChip(String label, boolean accent, View.OnClickListener onClick) {
        TextView tv = new TextView(this);
        tv.setText(label);
        tv.setTextSize(10f);
        tv.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        tv.setTextColor(accent ? Color.parseColor("#111111") : Color.parseColor("#DCDCDC"));
        tv.setPadding(dp(8), dp(4), dp(8), dp(4));
        GradientDrawable bg = new GradientDrawable();
        bg.setCornerRadius(dp(5));
        bg.setColor(accent ? Color.parseColor("#E6E6E6") : Color.parseColor("#2A2A2A"));
        bg.setStroke(dp(1), accent ? Color.WHITE : Color.parseColor("#525252"));
        tv.setBackground(bg);
        tv.setOnClickListener(onClick);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(5);
        tv.setLayoutParams(lp);
        return tv;
    }

    private void showAssetManagerModal(int tabIndex) {
        assetManagerTab = Math.max(0, Math.min(3, tabIndex));
        dismissPopovers();
        dismissModal();

        LinearLayout card = makeModalCard("Asset Manager");

        // 4 Category Tabs
        LinearLayout tabRow = new LinearLayout(this);
        tabRow.setOrientation(LinearLayout.HORIZONTAL);
        String[] tabNames = { "Textures", "Models", "Materials", "Projects" };
        for (int i = 0; i < tabNames.length; i++) {
            final int ti = i;
            TextView tabBtn = makeStudioToggleChip(tabNames[i], assetManagerTab == ti, v -> showAssetManagerModal(ti));
            LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(
                0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
            if (i > 0) tlp.leftMargin = dp(4);
            tabBtn.setGravity(Gravity.CENTER);
            tabRow.addView(tabBtn, tlp);
        }
        LinearLayout.LayoutParams tabRowLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tabRowLp.topMargin = dp(4);
        tabRowLp.bottomMargin = dp(8);
        card.addView(tabRow, tabRowLp);

        // Quick Action Row per Tab
        LinearLayout actionBar = new LinearLayout(this);
        actionBar.setOrientation(LinearLayout.HORIZONTAL);
        actionBar.setGravity(Gravity.CENTER_VERTICAL);
        if (assetManagerTab == 0) {
            actionBar.addView(makeStudioToggleChip("+ Import Image", true, v -> {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("image/*");
                startActivityForResult(intent, REQ_ASSET_TEX);
            }));
        } else if (assetManagerTab == 1) {
            actionBar.addView(makeStudioToggleChip("+ Import 3D", true, v -> {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("*/*");
                startActivityForResult(intent, REQ_ASSET_MODEL);
            }));
            TextView saveGlbBtn = makeStudioToggleChip("+ Save Scene GLB", false, v -> saveCurrentSceneToModelAssets());
            LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            glp.leftMargin = dp(6);
            actionBar.addView(saveGlbBtn, glp);
        } else if (assetManagerTab == 2) {
            actionBar.addView(makeStudioToggleChip("+ Save Selected Mat", true, v -> saveSelectedMaterialPreset()));
        } else {
            actionBar.addView(makeStudioToggleChip("+ Save Current Scene", true, v -> {
                hasActiveSession = true;
                saveCurrentProjectSilently();
                showStudioToast("Saved " + activeProjectName + ".fmproj");
                showAssetManagerModal(3);
            }));
        }
        LinearLayout.LayoutParams abLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        abLp.bottomMargin = dp(8);
        card.addView(actionBar, abLp);

        // Scrollable Asset List
        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);

        if (assetManagerTab == 0) {
            File[] texFiles = getAssetSubDir("textures").listFiles();
            if (texFiles != null) Arrays.sort(texFiles, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
            int count = 0;
            if (texFiles != null) {
                for (File tf : texFiles) {
                    if (!tf.isFile()) continue;
                    count++;
                    LinearLayout row = makeAssetItemRow();
                    ImageView thumb = new ImageView(this);
                    thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
                    try {
                        BitmapFactory.Options opts = new BitmapFactory.Options();
                        opts.inSampleSize = 2;
                        Bitmap tb = BitmapFactory.decodeFile(tf.getAbsolutePath(), opts);
                        if (tb != null) thumb.setImageBitmap(tb);
                    } catch (Exception ignored) {}
                    GradientDrawable tbg = new GradientDrawable();
                    tbg.setColor(Color.parseColor("#2A2A2A"));
                    tbg.setStroke(dp(1), Color.parseColor("#555555"));
                    tbg.setCornerRadius(dp(4));
                    thumb.setBackground(tbg);
                    LinearLayout.LayoutParams thLp = new LinearLayout.LayoutParams(dp(40), dp(40));
                    thLp.rightMargin = dp(8);
                    row.addView(thumb, thLp);

                    LinearLayout info = new LinearLayout(this);
                    info.setOrientation(LinearLayout.VERTICAL);
                    TextView nm = new TextView(this);
                    nm.setText(tf.getName());
                    nm.setTextSize(11f);
                    nm.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                    nm.setTextColor(Color.WHITE);
                    nm.setSingleLine(true);
                    info.addView(nm);
                    TextView meta = new TextView(this);
                    meta.setText(formatBytesShort(tf.length()));
                    meta.setTextSize(9.5f);
                    meta.setTypeface(Typeface.MONOSPACE);
                    meta.setTextColor(Color.parseColor("#8C8C8C"));
                    info.addView(meta);
                    row.addView(info, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                    row.addView(makeMiniActionChip("Apply", true, v -> {
                        try {
                            Bitmap full = BitmapFactory.decodeFile(tf.getAbsolutePath());
                            if (full != null) {
                                JSONObject h = new JSONObject(NativeBridge.getSceneHierarchyJson());
                                long selId = h.optLong("selected_id", 0);
                                applyTextureBitmapToObject(full, selId, tf.getName());
                                full.recycle();
                                dismissModal();
                            }
                        } catch (Exception e) {
                            showStudioToast("Apply failed: " + e.getMessage());
                        }
                    }));
                    row.addView(makeMiniActionChip("Ren", false, v -> showAssetRenameModal(tf, 0)));
                    row.addView(makeMiniActionChip("Del", false, v -> {
                        tf.delete();
                        showAssetManagerModal(0);
                    }));
                    list.addView(row);
                }
            }
            if (count == 0) {
                TextView empty = new TextView(this);
                empty.setText("No saved textures yet.\nTap '+ Import Image' or load a texture from Object Properties to cache it here.");
                empty.setTextSize(11f);
                empty.setTypeface(Typeface.MONOSPACE);
                empty.setTextColor(Color.parseColor("#8A8A8A"));
                empty.setPadding(dp(4), dp(14), dp(4), dp(14));
                list.addView(empty);
            }
        } else if (assetManagerTab == 1) {
            File[] modFiles = getAssetSubDir("models").listFiles();
            if (modFiles != null) Arrays.sort(modFiles, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
            int count = 0;
            if (modFiles != null) {
                for (File mf : modFiles) {
                    if (!mf.isFile()) continue;
                    count++;
                    LinearLayout row = makeAssetItemRow();
                    String fn = mf.getName();
                    int dot = fn.lastIndexOf('.');
                    String ext = dot > 0 ? fn.substring(dot + 1).toUpperCase(Locale.US) : "3D";

                    TextView badge = new TextView(this);
                    badge.setText(ext);
                    badge.setTextSize(9.5f);
                    badge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                    badge.setTextColor(Color.parseColor("#E6E6E6"));
                    badge.setGravity(Gravity.CENTER);
                    GradientDrawable bbg = new GradientDrawable();
                    bbg.setColor(Color.parseColor("#2A2A2A"));
                    bbg.setStroke(dp(1), Color.parseColor("#555555"));
                    bbg.setCornerRadius(dp(4));
                    badge.setBackground(bbg);
                    LinearLayout.LayoutParams bLp = new LinearLayout.LayoutParams(dp(40), dp(34));
                    bLp.rightMargin = dp(8);
                    row.addView(badge, bLp);

                    LinearLayout info = new LinearLayout(this);
                    info.setOrientation(LinearLayout.VERTICAL);
                    TextView nm = new TextView(this);
                    nm.setText(fn);
                    nm.setTextSize(11f);
                    nm.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                    nm.setTextColor(Color.WHITE);
                    nm.setSingleLine(true);
                    info.addView(nm);
                    TextView meta = new TextView(this);
                    meta.setText(formatBytesShort(mf.length()));
                    meta.setTextSize(9.5f);
                    meta.setTypeface(Typeface.MONOSPACE);
                    meta.setTextColor(Color.parseColor("#8C8C8C"));
                    info.addView(meta);
                    row.addView(info, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                    row.addView(makeMiniActionChip("+Add", true, v -> appendModelFromAssetFile(mf)));
                    row.addView(makeMiniActionChip("Open", false, v -> {
                        dismissModal();
                        loadModelFromFile(mf);
                    }));
                    row.addView(makeMiniActionChip("Del", false, v -> {
                        mf.delete();
                        showAssetManagerModal(1);
                    }));
                    list.addView(row);
                }
            }
            if (count == 0) {
                TextView empty = new TextView(this);
                empty.setText("No saved 3D models yet.\nImport any .glb/.obj/.fbx/.stl or tap '+ Save Scene GLB' to build your kitbash library.");
                empty.setTextSize(11f);
                empty.setTypeface(Typeface.MONOSPACE);
                empty.setTextColor(Color.parseColor("#8A8A8A"));
                empty.setPadding(dp(4), dp(14), dp(4), dp(14));
                list.addView(empty);
            }
        } else if (assetManagerTab == 2) {
            File[] matFiles = getAssetSubDir("materials").listFiles();
            if (matFiles != null) Arrays.sort(matFiles, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
            if (matFiles != null && matFiles.length > 0) {
                list.addView(makePanelSectionLabel("CUSTOM SAVED MATERIALS"));
                for (File mf : matFiles) {
                    if (!mf.isFile() || !mf.getName().endsWith(".fmmat")) continue;
                    try {
                        byte[] raw = new byte[(int) mf.length()];
                        try (FileInputStream fis = new FileInputStream(mf)) { fis.read(raw); }
                        JSONObject j = new JSONObject(new String(raw, java.nio.charset.StandardCharsets.UTF_8));
                        String mn = j.optString("name", mf.getName());
                        float r = (float) j.optDouble("r", 0.8);
                        float g = (float) j.optDouble("g", 0.8);
                        float b = (float) j.optDouble("b", 0.8);
                        float met = (float) j.optDouble("metallic", 0.0);
                        float rough = (float) j.optDouble("roughness", 0.45);
                        JSONArray em = j.optJSONArray("emissive");
                        float er = em != null ? (float) em.optDouble(0, 0) : 0f;
                        float eg = em != null ? (float) em.optDouble(1, 0) : 0f;
                        float eb = em != null ? (float) em.optDouble(2, 0) : 0f;

                        LinearLayout row = makeAssetItemRow();
                        View sw = new View(this);
                        GradientDrawable sbg = new GradientDrawable();
                        sbg.setColor(Color.rgb(Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)));
                        sbg.setStroke(dp(1), Color.parseColor("#888888"));
                        sbg.setCornerRadius(dp(16));
                        sw.setBackground(sbg);
                        LinearLayout.LayoutParams swLp = new LinearLayout.LayoutParams(dp(28), dp(28));
                        swLp.rightMargin = dp(8);
                        row.addView(sw, swLp);

                        LinearLayout info = new LinearLayout(this);
                        info.setOrientation(LinearLayout.VERTICAL);
                        TextView nm = new TextView(this);
                        nm.setText(mn);
                        nm.setTextSize(11f);
                        nm.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                        nm.setTextColor(Color.WHITE);
                        info.addView(nm);
                        TextView meta = new TextView(this);
                        meta.setText(String.format(Locale.US, "M:%.2f R:%.2f", met, rough));
                        meta.setTextSize(9.5f);
                        meta.setTypeface(Typeface.MONOSPACE);
                        meta.setTextColor(Color.parseColor("#8C8C8C"));
                        info.addView(meta);
                        row.addView(info, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                        row.addView(makeMiniActionChip("Apply", true, v -> {
                            applyMaterialPresetToSelected(mn, r, g, b, met, rough, er, eg, eb);
                            dismissModal();
                        }));
                        row.addView(makeMiniActionChip("Del", false, v -> {
                            mf.delete();
                            showAssetManagerModal(2);
                        }));
                        list.addView(row);
                    } catch (Exception ignored) {}
                }
            }
            list.addView(makePanelSectionLabel("STUDIO PBR PRESETS"));
            Object[][] builtins = {
                {"Forged Steel",    0.76f, 0.80f, 0.86f, 0.95f, 0.18f, 0f, 0f, 0f},
                {"Burnished Gold",  0.86f, 0.67f, 0.27f, 0.93f, 0.22f, 0f, 0f, 0f},
                {"Dark Obsidian",   0.09f, 0.10f, 0.14f, 0.85f, 0.20f, 0f, 0f, 0f},
                {"Matte Leather",   0.20f, 0.11f, 0.07f, 0.05f, 0.84f, 0f, 0f, 0f},
                {"Arcane Cyan",     0.18f, 0.88f, 1.00f, 0.10f, 0.12f, 0.35f, 1.85f, 2.35f},
                {"Crimson Ruby",    0.92f, 0.14f, 0.22f, 0.12f, 0.14f, 1.40f, 0.15f, 0.20f},
                {"Brushed Copper",  0.82f, 0.45f, 0.30f, 0.90f, 0.28f, 0f, 0f, 0f},
                {"Porcelain Clay",  0.92f, 0.91f, 0.88f, 0.02f, 0.35f, 0f, 0f, 0f}
            };
            for (Object[] p : builtins) {
                final String pn = (String) p[0];
                final float r = (Float) p[1], g = (Float) p[2], b = (Float) p[3];
                final float met = (Float) p[4], rough = (Float) p[5];
                final float er = (Float) p[6], eg = (Float) p[7], eb = (Float) p[8];
                LinearLayout row = makeAssetItemRow();
                View sw = new View(this);
                GradientDrawable sbg = new GradientDrawable();
                sbg.setColor(Color.rgb(Math.round(r * 255), Math.round(g * 255), Math.round(b * 255)));
                sbg.setStroke(dp(1), Color.parseColor("#888888"));
                sbg.setCornerRadius(dp(16));
                sw.setBackground(sbg);
                LinearLayout.LayoutParams swLp = new LinearLayout.LayoutParams(dp(28), dp(28));
                swLp.rightMargin = dp(8);
                row.addView(sw, swLp);

                LinearLayout info = new LinearLayout(this);
                info.setOrientation(LinearLayout.VERTICAL);
                TextView nm = new TextView(this);
                nm.setText(pn);
                nm.setTextSize(11f);
                nm.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                nm.setTextColor(Color.WHITE);
                info.addView(nm);
                TextView meta = new TextView(this);
                meta.setText(String.format(Locale.US, "M:%.2f R:%.2f%s", met, rough, (er + eg + eb > 0.01f ? " GLOW" : "")));
                meta.setTextSize(9.5f);
                meta.setTypeface(Typeface.MONOSPACE);
                meta.setTextColor(Color.parseColor("#8C8C8C"));
                info.addView(meta);
                row.addView(info, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                row.addView(makeMiniActionChip("Apply", true, v -> {
                    applyMaterialPresetToSelected(pn, r, g, b, met, rough, er, eg, eb);
                    dismissModal();
                }));
                list.addView(row);
            }
        } else {
            File[] pFiles = getProjectFiles();
            int count = 0;
            for (File pf : pFiles) {
                if (!pf.isFile() || !isSupported3DModel(pf.getName())) continue;
                count++;
                LinearLayout row = makeAssetItemRow();
                LinearLayout info = new LinearLayout(this);
                info.setOrientation(LinearLayout.VERTICAL);
                TextView nm = new TextView(this);
                nm.setText(pf.getName());
                nm.setTextSize(11f);
                nm.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                nm.setTextColor(Color.WHITE);
                nm.setSingleLine(true);
                info.addView(nm);
                TextView meta = new TextView(this);
                meta.setText(formatBytesShort(pf.length()));
                meta.setTextSize(9.5f);
                meta.setTypeface(Typeface.MONOSPACE);
                meta.setTextColor(Color.parseColor("#8C8C8C"));
                info.addView(meta);
                row.addView(info, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

                row.addView(makeMiniActionChip("Load", true, v -> {
                    dismissModal();
                    loadModelFromFile(pf);
                }));
                row.addView(makeMiniActionChip("Ren", false, v -> showAssetRenameModal(pf, 3)));
                row.addView(makeMiniActionChip("Del", false, v -> {
                    pf.delete();
                    showAssetManagerModal(3);
                }));
                list.addView(row);
            }
            if (count == 0) {
                TextView empty = new TextView(this);
                empty.setText("No saved projects yet.\nTap '+ Save Current Scene' to save your work.");
                empty.setTextSize(11f);
                empty.setTypeface(Typeface.MONOSPACE);
                empty.setTextColor(Color.parseColor("#8A8A8A"));
                empty.setPadding(dp(4), dp(14), dp(4), dp(14));
                list.addView(empty);
            }
        }

        scroll.addView(list);
        LinearLayout.LayoutParams scrollLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, dp(290));
        scrollLp.bottomMargin = dp(10);
        card.addView(scroll, scrollLp);

        LinearLayout footer = new LinearLayout(this);
        footer.setOrientation(LinearLayout.HORIZONTAL);
        footer.setGravity(Gravity.END);
        footer.addView(makeStudioToggleChip("Close", true, v -> dismissModal()));
        card.addView(footer);

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
            dp(400), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER);
        modalOverlay.addView(card, lp);
        modalOverlay.setVisibility(View.VISIBLE);
    }

    // =========================================================================
    // VFX NODE INSPECTOR (v5.2.1: Editable VFX Nodes directly inside Scene Explorer)
    // =========================================================================
    private void createEmptyGroupNode() {
        NativeBridge.execJson("{\"cmd\":\"create_group\"}");
        vfxNodeSelected = false;
        if (!explorerOpen) {
            explorerOpen = true;
            explorerDrawer.setVisibility(View.VISIBLE);
            setTopTabHighlight(explorerTabIcon, explorerTabLabel, "explorer", true);
        }
        glView.reloadMesh();
        refreshSceneUi();
        showStudioToast("Created Group");
    }

    private void addExplorerObjectTreeRows(
        JSONObject o, int depth, int selCount, JSONArray allObjs,
        java.util.HashMap<Long, java.util.ArrayList<JSONObject>> childrenMap,
        JSONArray vfxEmitters, int vfxSelIdx,
        java.util.HashMap<Long, java.util.ArrayList<Integer>> vfxByParent
    ) {
        if (o == null || depth > 12) return;
        final long id = o.optLong("id", -1L);
        final String name = o.optString("name", "Object");
        final boolean sel = !vfxNodeSelected && o.optBoolean("selected", false);
        final boolean vis = o.optBoolean("visible", true);
        final String kind = o.optString("kind", "mesh");
        final boolean isGroup = "group".equals(kind);
        final int vCount = o.optInt("verts", 0);
        final int fCount = o.optInt("faces", 0);
        final int kCount = o.optInt("keys", 0);
        final long parentId = o.isNull("parent_id") ? -1L : o.optLong("parent_id", -1L);

        java.util.ArrayList<JSONObject> kids = childrenMap.get(id);
        java.util.ArrayList<Integer> vfxKids = vfxByParent.get(id);
        int totalKids = (kids != null ? kids.size() : 0) + (vfxKids != null ? vfxKids.size() : 0);
        boolean hasKids = isGroup || totalKids > 0;
        boolean collapsed = collapsedGroups.contains(id);

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(6 + depth * 13), dp(5), dp(6), dp(5));
        GradientDrawable rbg = new GradientDrawable();
        rbg.setColor(sel ? Color.parseColor("#383838") : (isGroup ? Color.parseColor("#1A1A1E") : Color.TRANSPARENT));
        rbg.setCornerRadius(dp(7));
        if (sel) rbg.setStroke(dp(1), cAccent());
        row.setBackground(rbg);

        if (hasKids) {
            TextView chev = new TextView(this);
            chev.setText(collapsed ? "▸" : "▾");
            chev.setTextColor(Color.parseColor("#A8A8B4"));
            chev.setTextSize(11f);
            chev.setGravity(Gravity.CENTER);
            chev.setPadding(dp(2), dp(2), dp(4), dp(2));
            chev.setOnClickListener(v -> {
                if (collapsedGroups.contains(id)) collapsedGroups.remove(id);
                else collapsedGroups.add(id);
                refreshSceneUi();
            });
            row.addView(chev, new LinearLayout.LayoutParams(dp(18), dp(20)));
        }

        if (multiSelectMode || selCount > 1) {
            ImageView chk = new ImageView(this);
            chk.setPadding(dp(2), dp(2), dp(4), dp(2));
            chk.setImageDrawable(new OutlineIconDrawable(
                this, sel ? "check_on" : "check_off",
                sel ? Color.parseColor("#FF9A3C") : Color.parseColor("#7C828C")));
            chk.setOnClickListener(v -> {
                NativeBridge.toggleSelectObject(id);
                glView.reloadMesh();
                refreshSceneUi();
            });
            row.addView(chk, new LinearLayout.LayoutParams(dp(20), dp(20)));
        }

        ImageView icon = new ImageView(this);
        icon.setLayoutParams(new LinearLayout.LayoutParams(dp(15), dp(15)));
        String iconKey = isGroup ? "explorer"
            : ("camera".equals(kind) ? "anim_cam_track"
            : (kind.startsWith("light_") ? "light_sun" : (kCount > 0 ? "anim_key_insert" : "add_cube")));
        icon.setImageDrawable(new OutlineIconDrawable(this, iconKey, sel));
        row.addView(icon);

        TextView lbl = new TextView(this);
        String meta;
        if (isGroup) {
            meta = " [GRP " + totalKids + "]";
        } else if ("camera".equals(kind)) {
            meta = kCount > 0 ? (" [CAM " + kCount + "k]") : " [CAM]";
        } else if (kind.startsWith("light_")) {
            meta = kCount > 0 ? (" [LGT " + kCount + "k]") : " [LGT]";
        } else {
            meta = kCount > 0 ? (" [" + kCount + "k]") : (" (" + vCount + "v " + fCount + "f)");
        }
        lbl.setText(" " + name + meta);
        lbl.setTextSize(11f);
        lbl.setTypeface(null, isGroup ? Typeface.BOLD : Typeface.NORMAL);
        lbl.setTextColor(vis ? (sel ? Color.WHITE : (isGroup ? Color.parseColor("#E6E6EE") : Color.parseColor("#CCCCCC"))) : Color.parseColor("#666666"));
        lbl.setSingleLine(true);
        row.addView(lbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageView eyeBtn = new ImageView(this);
        eyeBtn.setPadding(dp(4), dp(4), dp(4), dp(4));
        eyeBtn.setImageDrawable(new OutlineIconDrawable(
            this, vis ? "eye_on" : "eye_off", vis ? Color.WHITE : Color.parseColor("#666666")));
        eyeBtn.setOnClickListener(v -> {
            NativeBridge.toggleVisibility(id);
            glView.reloadMesh();
            refreshSceneUi();
        });
        row.addView(eyeBtn, new LinearLayout.LayoutParams(dp(24), dp(24)));

        row.setOnClickListener(v -> {
            boolean wasVfx = vfxNodeSelected;
            vfxNodeSelected = false;
            if (multiSelectMode) {
                NativeBridge.toggleSelectObject(id);
            } else if (sel && !wasVfx && selCount <= 1) {
                NativeBridge.clearSelection();
            } else {
                NativeBridge.selectObject(id);
            }
            glView.reloadMesh();
            refreshSceneUi();
        });
        row.setOnLongClickListener(v -> {
            vfxNodeSelected = false;
            NativeBridge.selectObject(id);
            showExplorerNodeActionsModal(id, name, isGroup, parentId > 0, allObjs);
            return true;
        });

        LinearLayout.LayoutParams rlp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        rlp.bottomMargin = dp(3);
        explorerTreeContainer.addView(row, rlp);

        if (!collapsed) {
            if (kids != null) {
                for (JSONObject kid : kids) {
                    addExplorerObjectTreeRows(kid, depth + 1, selCount, allObjs, childrenMap, vfxEmitters, vfxSelIdx, vfxByParent);
                }
            }
            if (vfxKids != null && vfxEmitters != null) {
                for (int vi : vfxKids) {
                    addExplorerVfxRow(vfxEmitters.optJSONObject(vi), vi, vfxSelIdx, depth + 1, allObjs);
                }
            }
        }
    }

    private void addExplorerVfxRow(JSONObject vo, int emIdx, int vfxSelIdx, int depth, JSONArray allObjs) {
        if (vo == null) return;
        final String vName = vo.optString("name", "ParticleEmitter");
        final boolean vEn = vo.optBoolean("enabled", true);
        final int pCount = vo.optInt("count", 0);
        final boolean vSel = vfxNodeSelected && (emIdx == vfxSelIdx);

        LinearLayout vRow = new LinearLayout(this);
        vRow.setOrientation(LinearLayout.HORIZONTAL);
        vRow.setGravity(Gravity.CENTER_VERTICAL);
        vRow.setPadding(dp(8 + depth * 13), dp(5), dp(6), dp(5));
        GradientDrawable vbg = new GradientDrawable();
        vbg.setColor(vSel ? Color.parseColor("#383838") : Color.TRANSPARENT);
        vbg.setCornerRadius(dp(7));
        if (vSel) vbg.setStroke(dp(1), cAccent());
        vRow.setBackground(vbg);

        ImageView vIcon = new ImageView(this);
        vIcon.setLayoutParams(new LinearLayout.LayoutParams(dp(15), dp(15)));
        vIcon.setImageDrawable(new OutlineIconDrawable(this, "light_sun", vSel));
        vRow.addView(vIcon);

        TextView vLbl = new TextView(this);
        vLbl.setText(" " + vName + " [VFX " + pCount + "p]");
        vLbl.setTextSize(11f);
        vLbl.setTextColor(vEn ? (vSel ? Color.WHITE : Color.parseColor("#D8C8A0")) : Color.parseColor("#666666"));
        vLbl.setSingleLine(true);
        vRow.addView(vLbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        ImageView vEye = new ImageView(this);
        vEye.setPadding(dp(4), dp(4), dp(4), dp(4));
        vEye.setImageDrawable(new OutlineIconDrawable(
            this, vEn ? "eye_on" : "eye_off", vEn ? Color.WHITE : Color.parseColor("#666666")));
        vEye.setOnClickListener(v -> {
            NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"toggle_emitter\",\"idx\":" + emIdx + "}");
            refreshSceneUi();
        });
        vRow.addView(vEye, new LinearLayout.LayoutParams(dp(24), dp(24)));

        vRow.setOnClickListener(v -> {
            if (vSel) {
                vfxNodeSelected = false;
                refreshSceneUi();
                return;
            }
            vfxNodeSelected = true;
            NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"select_emitter\",\"idx\":" + emIdx + "}");
            refreshSceneUi();
        });
        vRow.setOnLongClickListener(v -> {
            vfxNodeSelected = true;
            NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"select_emitter\",\"idx\":" + emIdx + "}");
            showMoveToGroupModal(-1L, true, allObjs);
            return true;
        });

        LinearLayout.LayoutParams vlp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        vlp.bottomMargin = dp(3);
        explorerTreeContainer.addView(vRow, vlp);
    }

    private void showExplorerNodeActionsModal(long objId, String name, boolean isGroup, boolean hasParent, JSONArray allObjs) {
        modalOverlay.removeAllViews();
        LinearLayout card = makeModalCard(name);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(6);

        card.addView(makeMiniActionChip("Rename", false, v -> {
            dismissModal();
            showRenameModal(objId, name);
        }), lp);
        card.addView(makeMiniActionChip("Move to Group / Set Parent", true, v -> {
            dismissModal();
            showMoveToGroupModal(objId, false, allObjs);
        }), lp);
        if (hasParent) {
            card.addView(makeMiniActionChip("Unparent (Move to Root)", false, v -> {
                dismissModal();
                NativeBridge.execJson("{\"cmd\":\"set_parent\",\"id\":" + objId + ",\"parent_id\":0}");
                glView.reloadMesh();
                refreshSceneUi();
                showStudioToast("Moved to Root");
            }), lp);
        }
        if (isGroup) {
            card.addView(makeMiniActionChip("Ungroup Children", false, v -> {
                dismissModal();
                NativeBridge.execJson("{\"cmd\":\"ungroup\",\"id\":" + objId + "}");
                glView.reloadMesh();
                refreshSceneUi();
                showStudioToast("Ungrouped " + name);
            }), lp);
        }
        card.addView(makeMiniActionChip("Cancel", false, v -> dismissModal()));
        modalOverlay.addView(card, new FrameLayout.LayoutParams(dp(270), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private void showMoveToGroupModal(long targetObjId, boolean isVfxNode, JSONArray allObjs) {
        modalOverlay.removeAllViews();
        LinearLayout card = makeModalCard(isVfxNode ? "Parent VFX Node To..." : "Move to Group / Parent");

        ScrollView sv = new ScrollView(this);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);

        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.bottomMargin = dp(6);

        list.addView(makeMiniActionChip("Root (No Parent)", false, v -> {
            dismissModal();
            if (isVfxNode) {
                NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"parent_id\":0}");
            } else {
                NativeBridge.execJson("{\"cmd\":\"set_parent\",\"id\":" + targetObjId + ",\"parent_id\":0}");
            }
            glView.reloadMesh();
            refreshSceneUi();
            showStudioToast("Moved to Root");
        }), lp);

        if (allObjs != null) {
            for (int pass = 0; pass < 2; pass++) {
                for (int i = 0; i < allObjs.length(); i++) {
                    JSONObject o = allObjs.optJSONObject(i);
                    if (o == null) continue;
                    long cid = o.optLong("id", -1L);
                    if (!isVfxNode && cid == targetObjId) continue;
                    boolean isGrp = "group".equals(o.optString("kind", ""));
                    if ((pass == 0 && !isGrp) || (pass == 1 && isGrp)) continue;
                    final long parentTarget = cid;
                    final String pName = o.optString("name", "Object");
                    String label = (isGrp ? "[GRP] " : "") + pName;
                    list.addView(makeMiniActionChip(label, isGrp, v -> {
                        dismissModal();
                        if (isVfxNode) {
                            NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"parent_id\":" + parentTarget + "}");
                        } else {
                            String res = NativeBridge.execJson("{\"cmd\":\"set_parent\",\"id\":" + targetObjId + ",\"parent_id\":" + parentTarget + "}");
                            if (res != null && res.contains("\"ok\":false")) {
                                showStudioToast("Cannot create cycle");
                                return;
                            }
                        }
                        collapsedGroups.remove(parentTarget);
                        glView.reloadMesh();
                        refreshSceneUi();
                        showStudioToast("Parented to " + pName);
                    }), lp);
                }
            }
        }

        sv.addView(list);
        card.addView(sv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(220)));

        LinearLayout foot = new LinearLayout(this);
        foot.setGravity(Gravity.END);
        foot.setPadding(0, dp(8), 0, 0);
        foot.addView(makeMiniActionChip("Cancel", false, v -> dismissModal()));
        card.addView(foot);
        modalOverlay.addView(card, new FrameLayout.LayoutParams(dp(285), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private void addVfxNodeAndSelect(String preset) {
        NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"add_emitter\",\"preset\":\"" + preset + "\"}");
        NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"burst\",\"count\":16}");
        vfxNodeSelected = true;
        vfxStudioTab = 0;
        if (!explorerOpen) {
            explorerOpen = true;
            explorerDrawer.setVisibility(View.VISIBLE);
            setTopTabHighlight(explorerTabIcon, explorerTabLabel, "explorer", true);
        }
        refreshSceneUi();
        showStudioToast("Added ParticleEmitter");
    }

    private void launchVfxTexturePicker(boolean isFlipbookSheet) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("image/*");
        startActivityForResult(intent, isFlipbookSheet ? REQ_VFX_FLIPBOOK : REQ_VFX_TEX);
    }

    private void applyVfxTextureFromUri(Uri uri, boolean isFlipbookSheet) {
        try (InputStream is = getContentResolver().openInputStream(uri)) {
            if (is == null) { showStudioToast("Cannot open image"); return; }
            Bitmap bmp = BitmapFactory.decodeStream(is);
            if (bmp == null) { showStudioToast("Unsupported image"); return; }
            String texName = sanitizeAssetFilename(getDisplayNameFromUri(uri), isFlipbookSheet ? "flipbook.png" : "particle_tex.png");
            if (!texName.toLowerCase(Locale.US).endsWith(".png")) {
                int d = texName.lastIndexOf('.');
                texName = (d > 0 ? texName.substring(0, d) : texName) + ".png";
            }
            saveBitmapToAssetTextures(bmp, texName);
            applyVfxTextureBitmap(bmp, texName, isFlipbookSheet);
            bmp.recycle();
        } catch (Exception e) {
            showStudioToast("VFX texture failed: " + e.getMessage());
        }
    }

    private void applyVfxTextureBitmap(Bitmap bmp, String label, boolean isFlipbookSheet) {
        try {
            int maxDim = 256;
            int w = bmp.getWidth();
            int h = bmp.getHeight();
            Bitmap src = bmp;
            boolean created = false;
            if (w > maxDim || h > maxDim) {
                float scale = Math.min((float) maxDim / w, (float) maxDim / h);
                int nw = Math.max(1, Math.round(w * scale));
                int nh = Math.max(1, Math.round(h * scale));
                src = Bitmap.createScaledBitmap(bmp, nw, nh, true);
                created = (src != bmp);
                w = nw;
                h = nh;
            }
            int[] pixels = new int[w * h];
            src.getPixels(pixels, 0, w, 0, 0, w, h);
            if (created) src.recycle();
            byte[] rgba = new byte[w * h * 4];
            for (int i = 0; i < pixels.length; i++) {
                int p = pixels[i];
                rgba[i * 4]     = (byte) ((p >> 16) & 0xFF);
                rgba[i * 4 + 1] = (byte) ((p >> 8) & 0xFF);
                rgba[i * 4 + 2] = (byte) (p & 0xFF);
                rgba[i * 4 + 3] = (byte) ((p >>> 24) & 0xFF);
            }
            String b64 = Base64.encodeToString(rgba, Base64.NO_WRAP);
            JSONObject cmd = new JSONObject();
            cmd.put("cmd", "vfx_set_texture");
            cmd.put("width", w);
            cmd.put("height", h);
            cmd.put("name", label);
            cmd.put("auto_flipbook", isFlipbookSheet);
            cmd.put("rgba_b64", b64);
            String resStr = NativeBridge.execJson(cmd.toString());
            glView.reloadMesh();
            refreshSceneUi();
            if (resStr != null && resStr.contains("\"ok\":true")) {
                showStudioToast((isFlipbookSheet ? "Flipbook: " : "Texture: ") + label + " (" + w + "x" + h + ")");
            } else {
                showStudioToast("VFX texture error");
            }
        } catch (Exception e) {
            showStudioToast("VFX texture failed: " + e.getMessage());
        }
    }

    private void showPickVfxAssetTextureModal(boolean isFlipbookSheet) {
        File dir = getAssetSubDir("textures");
        File[] files = dir.listFiles((d, nm) -> {
            String lo = nm.toLowerCase(Locale.US);
            return lo.endsWith(".png") || lo.endsWith(".jpg") || lo.endsWith(".jpeg") || lo.endsWith(".webp");
        });
        if (files == null || files.length == 0) {
            showStudioToast("No saved textures yet — tap Import Image");
            return;
        }
        java.util.Arrays.sort(files, (a, b) -> Long.compare(b.lastModified(), a.lastModified()));
        modalOverlay.removeAllViews();
        LinearLayout card = makeModalCard(isFlipbookSheet ? "Pick Flipbook Sheet" : "Pick Particle Texture");

        ScrollView sv = new ScrollView(this);
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        for (File f : files) {
            final File tf = f;
            TextView row = makeMiniActionChip(tf.getName(), false, v -> {
                dismissModal();
                Bitmap bmp = BitmapFactory.decodeFile(tf.getAbsolutePath());
                if (bmp != null) {
                    applyVfxTextureBitmap(bmp, tf.getName(), isFlipbookSheet);
                    bmp.recycle();
                } else {
                    showStudioToast("Cannot decode " + tf.getName());
                }
            });
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.bottomMargin = dp(6);
            list.addView(row, lp);
        }
        sv.addView(list);
        card.addView(sv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(220)));

        LinearLayout foot = new LinearLayout(this);
        foot.setGravity(Gravity.END);
        foot.setPadding(0, dp(8), 0, 0);
        foot.addView(makeMiniActionChip("Cancel", false, v -> dismissModal()));
        card.addView(foot);
        modalOverlay.addView(card, new FrameLayout.LayoutParams(dp(295), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        modalOverlay.setVisibility(View.VISIBLE);
    }

    private void showRenameVfxNodeModal(String currentName) {
        showCustomInputModal("Rename VFX Node", currentName, false, "Rename", name -> {
            String nm = name.trim().replace("\"", "");
            if (!nm.isEmpty()) {
                NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"rename_emitter\",\"name\":\"" + nm + "\"}");
                refreshSceneUi();
                showStudioToast("Renamed -> " + nm);
            }
        });
    }

    private JSONObject fetchVfxState() {
        try {
            String raw = NativeBridge.execJson("{\"cmd\":\"vfx_get_state\"}");
            JSONObject root = new JSONObject(raw);
            return root.optJSONObject("vfx");
        } catch (Exception e) {
            return null;
        }
    }

    private void sendVfxNodeCmd(String json, boolean refresh) {
        NativeBridge.execJson(json);
        if (refresh) refreshSceneUi();
    }

    private LinearLayout makeVfxStepperRow(String label, String valueText, Runnable onMinus, Runnable onPlus) {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(0, dp(2), 0, dp(2));

        TextView lbl = new TextView(this);
        lbl.setText(label);
        lbl.setTextColor(Color.parseColor("#B8B8C0"));
        lbl.setTextSize(9.8f);
        lbl.setTypeface(Typeface.MONOSPACE);
        row.addView(lbl, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        row.addView(makeMiniActionChip("-", false, v -> onMinus.run()));
        TextView val = new TextView(this);
        val.setText(valueText);
        val.setTextColor(Color.WHITE);
        val.setTextSize(9.8f);
        val.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        val.setGravity(Gravity.CENTER);
        val.setMinWidth(dp(48));
        row.addView(val);
        row.addView(makeMiniActionChip("+", false, v -> onPlus.run()));
        return row;
    }

    private LinearLayout makeVfxChipRow(String[] labels, int activeIdx, java.util.function.IntConsumer onPick) {
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.setHorizontalScrollBarEnabled(false);
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setPadding(0, dp(3), 0, dp(3));
        for (int i = 0; i < labels.length; i++) {
            final int idx = i;
            TextView c = makeMiniActionChip(labels[i], idx == activeIdx, v -> onPick.accept(idx));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
            lp.rightMargin = dp(4);
            row.addView(c, lp);
        }
        hs.addView(row);
        LinearLayout wrap = new LinearLayout(this);
        wrap.setOrientation(LinearLayout.VERTICAL);
        wrap.addView(hs);
        return wrap;
    }

    private void populateVfxNodeInspector(LinearLayout box, JSONObject st) {
        boolean playing = st.optBoolean("playing", false);
        int totalP = st.optInt("total_particles", 0);
        JSONObject sel = st.optJSONObject("selected");
        JSONArray nodes = st.optJSONArray("nodes");
        JSONObject comp = st.optJSONObject("compositor");
        if (sel == null) return;

        final String nodeName = sel.optString("name", "VFX_Emitter");

        // 1. Node Title + Status Badge
        LinearLayout hdr = new LinearLayout(this);
        hdr.setOrientation(LinearLayout.HORIZONTAL);
        hdr.setGravity(Gravity.CENTER_VERTICAL);
        hdr.setPadding(0, 0, 0, dp(4));
        TextView title = new TextView(this);
        title.setText(nodeName);
        title.setTextColor(Color.WHITE);
        title.setTextSize(11.5f);
        title.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        title.setSingleLine(true);
        hdr.addView(title, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));

        TextView badge = new TextView(this);
        badge.setText((playing ? "LIVE " : "PAUSED ") + totalP + "p");
        badge.setTextColor(playing ? Color.parseColor("#8CE99A") : Color.parseColor("#9AA0A6"));
        badge.setTextSize(9.2f);
        badge.setTypeface(Typeface.MONOSPACE);
        hdr.addView(badge);
        box.addView(hdr);

        // 2. Node Transport & Actions Row (Play/Pause, Burst, Reset, Rename, Del)
        HorizontalScrollView actHs = new HorizontalScrollView(this);
        actHs.setHorizontalScrollBarEnabled(false);
        LinearLayout actRow = new LinearLayout(this);
        actRow.setOrientation(LinearLayout.HORIZONTAL);
        actRow.setPadding(0, 0, 0, dp(4));
        actRow.addView(makeMiniActionChip(playing ? "Pause" : "Play", true, v ->
            sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"toggle\"}", true)));
        actRow.addView(makeSpacer(dp(4)));
        actRow.addView(makeMiniActionChip("Burst", false, v ->
            sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"burst\",\"count\":36}", true)));
        actRow.addView(makeSpacer(dp(4)));
        actRow.addView(makeMiniActionChip("Reset", false, v ->
            sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"reset\"}", true)));
        actRow.addView(makeSpacer(dp(4)));
        actRow.addView(makeMiniActionChip("Rename", false, v -> showRenameVfxNodeModal(nodeName)));
        actRow.addView(makeSpacer(dp(4)));
        actRow.addView(makeMiniActionChip("Del", false, v -> {
            NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"delete_emitter\"}");
            refreshSceneUi();
        }));
        actHs.addView(actRow);
        box.addView(actHs);

        // 3. 3D Node Position Transform (X / Y / Z)
        JSONArray posArr = sel.optJSONArray("pos");
        final double px = posArr != null ? posArr.optDouble(0, 0.0) : 0.0;
        final double py = posArr != null ? posArr.optDouble(1, 0.2) : 0.2;
        final double pz = posArr != null ? posArr.optDouble(2, 0.0) : 0.0;
        box.addView(makeVfxStepperRow("Pos X", String.format(Locale.US, "%.2f", px),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px - 0.5, py, pz), true),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px + 0.5, py, pz), true)));
        box.addView(makeVfxStepperRow("Pos Y", String.format(Locale.US, "%.2f", py),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px, py - 0.5, pz), true),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px, py + 0.5, pz), true)));
        box.addView(makeVfxStepperRow("Pos Z", String.format(Locale.US, "%.2f", pz),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px, py, pz - 0.5), true),
            () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"pos\":[%.2f,%.2f,%.2f]}", px, py, pz + 0.5), true)));

        // 4. 9 Inline Roblox ParticleEmitter + Blender VFX Sub-Tabs inside the Explorer Inspector
        String[] tabNames = new String[]{"Emitter", "Texture", "Flipbook", "Curve", "NumSeq", "ColorSeq", "Nodes", "Sim", "Comp"};
        box.addView(makeVfxChipRow(tabNames, vfxStudioTab, idx -> {
            vfxStudioTab = idx;
            refreshSceneUi();
        }));

        if (vfxStudioTab == 0) {
            // TAB 0: ROBLOX PARTICLE EMITTER PROPERTIES & OPTIONAL PRESETS
            TextView preLbl = new TextView(this);
            preLbl.setText("PRESETS (OPTIONAL)");
            preLbl.setTextColor(Color.parseColor("#888892"));
            preLbl.setTextSize(8.5f);
            preLbl.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            box.addView(preLbl);

            String[] presets = new String[]{"Default", "Fire", "Smoke", "Sparks", "Nova", "Slash", "Snow"};
            box.addView(makeVfxChipRow(presets, -1, idx -> {
                String p = presets[idx].toLowerCase(Locale.US);
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"preset\",\"preset\":\"" + p + "\"}", false);
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"burst\",\"count\":20}", true);
            }));

            // EmissionDirection (Roblox-style)
            String[] dirs = new String[]{"Top", "Bottom", "Front", "Back", "Left", "Right"};
            String curDir = sel.optString("emission_dir", "Top");
            int dirIdx = 0;
            for (int i = 0; i < dirs.length; i++) if (dirs[i].equalsIgnoreCase(curDir)) dirIdx = i;
            box.addView(makeVfxChipRow(dirs, dirIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"emission_dir\":\"" + dirs[idx] + "\"}", true)));

            // Shape + ShapeStyle + LockedToPart
            String[] shapes = new String[]{"Box", "Sphere", "Cone", "Ring", "Point"};
            String curShape = sel.optString("shape", "Box");
            int shIdx = 0;
            for (int i = 0; i < shapes.length; i++) if (shapes[i].equalsIgnoreCase(curShape)) shIdx = i;
            box.addView(makeVfxChipRow(shapes, shIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"shape\":\"" + shapes[idx] + "\"}", true)));

            final String shStyle = sel.optString("shape_style", "Volume");
            final boolean locked = sel.optBoolean("locked_to_part", false);
            LinearLayout optRow = new LinearLayout(this);
            optRow.setOrientation(LinearLayout.HORIZONTAL);
            optRow.setPadding(0, dp(2), 0, dp(4));
            optRow.addView(makeMiniActionChip("Style: " + shStyle, true, v -> {
                String next = "Volume".equalsIgnoreCase(shStyle) ? "Surface" : "Volume";
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"shape_style\":\"" + next + "\"}", true);
            }));
            optRow.addView(makeSpacer(dp(5)));
            optRow.addView(makeMiniActionChip(locked ? "LockedToPart: ON" : "LockedToPart: OFF", locked, v ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"locked_to_part\":" + (!locked) + "}", true)));
            box.addView(optRow);

            final double rate = sel.optDouble("rate", 20.0);
            final double life = sel.optDouble("lifetime", 1.8);
            final double speed = sel.optDouble("speed", 3.0);
            final double spread = sel.optDouble("spread", 18.0);
            final double size = sel.optDouble("size", 0.55);
            final double rotSpd = sel.optDouble("rot_speed", 0.0);
            final double timeScale = sel.optDouble("time_scale", 1.0);
            final double radius = sel.optDouble("radius", 0.35);

            box.addView(makeVfxStepperRow("Rate (/s)", String.format(Locale.US, "%.0f", rate),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"rate\":%.1f}", Math.max(0, rate - 10)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"rate\":%.1f}", Math.min(200, rate + 10)), true)));
            box.addView(makeVfxStepperRow("Lifetime (s)", String.format(Locale.US, "%.2f", life),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"lifetime\":%.2f}", Math.max(0.2, life - 0.2)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"lifetime\":%.2f}", Math.min(10.0, life + 0.2)), true)));
            box.addView(makeVfxStepperRow("Speed", String.format(Locale.US, "%.2f", speed),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"speed\":%.2f}", Math.max(0.0, speed - 0.5)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"speed\":%.2f}", Math.min(20.0, speed + 0.5)), true)));
            box.addView(makeVfxStepperRow("SpreadAngle", String.format(Locale.US, "%.0f°", spread),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"spread\":%.1f}", Math.max(0.0, spread - 15.0)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"spread\":%.1f}", Math.min(180.0, spread + 15.0)), true)));
            box.addView(makeVfxStepperRow("Size", String.format(Locale.US, "%.2f", size),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"size\":%.2f}", Math.max(0.05, size - 0.1)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"size\":%.2f}", Math.min(5.0, size + 0.1)), true)));
            box.addView(makeVfxStepperRow("RotSpeed", String.format(Locale.US, "%.0f°/s", rotSpd),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"rot_speed\":%.1f}", Math.max(-360.0, rotSpd - 30.0)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"rot_speed\":%.1f}", Math.min(360.0, rotSpd + 30.0)), true)));
            box.addView(makeVfxStepperRow("TimeScale", String.format(Locale.US, "%.2fx", timeScale),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"time_scale\":%.2f}", Math.max(0.0, timeScale - 0.25)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"time_scale\":%.2f}", Math.min(3.0, timeScale + 0.25)), true)));
            box.addView(makeVfxStepperRow("ShapeRadius", String.format(Locale.US, "%.2f", radius),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"radius\":%.2f}", Math.max(0.05, radius - 0.15)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"radius\":%.2f}", Math.min(10.0, radius + 0.15)), true)));
        } else if (vfxStudioTab == 1) {
            // TAB 1: TEXTURE & ROBLOX APPEARANCE SETTINGS
            String texName = sel.optString("texture_name", "SoftGlow");
            boolean hasCustom = sel.optBoolean("has_custom_texture", false);
            int tw = sel.optInt("tex_w", 0);
            int th = sel.optInt("tex_h", 0);

            TextView texInfo = new TextView(this);
            texInfo.setText("Texture: " + texName + (hasCustom ? " (" + tw + "x" + th + " Custom)" : " (Procedural)"));
            texInfo.setTextColor(Color.parseColor("#E0E0E8"));
            texInfo.setTextSize(9.5f);
            texInfo.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            texInfo.setPadding(0, dp(2), 0, dp(4));
            box.addView(texInfo);

            HorizontalScrollView tActHs = new HorizontalScrollView(this);
            tActHs.setHorizontalScrollBarEnabled(false);
            LinearLayout tAct = new LinearLayout(this);
            tAct.setOrientation(LinearLayout.HORIZONTAL);
            tAct.setPadding(0, 0, 0, dp(5));
            tAct.addView(makeMiniActionChip("Import Image", true, v -> launchVfxTexturePicker(false)));
            tAct.addView(makeSpacer(dp(4)));
            tAct.addView(makeMiniActionChip("From Assets", false, v -> showPickVfxAssetTextureModal(false)));
            if (hasCustom) {
                tAct.addView(makeSpacer(dp(4)));
                tAct.addView(makeMiniActionChip("Clear Custom", false, v -> {
                    NativeBridge.execJson("{\"cmd\":\"vfx_set_texture\",\"clear\":true}");
                    glView.reloadMesh();
                    refreshSceneUi();
                }));
            }
            tActHs.addView(tAct);
            box.addView(tActHs);

            TextView builtLbl = new TextView(this);
            builtLbl.setText("BUILT-IN TEXTURES");
            builtLbl.setTextColor(Color.parseColor("#888892"));
            builtLbl.setTextSize(8.5f);
            builtLbl.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            box.addView(builtLbl);

            String[] styles = new String[]{"SoftGlow", "Fireball", "SmokePuff", "SparkStar", "EnergyRing", "ElectricBolt"};
            int stIdx = -1;
            if (!hasCustom) {
                for (int i = 0; i < styles.length; i++) if (styles[i].equalsIgnoreCase(texName)) stIdx = i;
            }
            box.addView(makeVfxChipRow(styles, stIdx, idx -> {
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"texture_style\":\"" + styles[idx] + "\"}", true);
                glView.reloadMesh();
            }));

            final double lightEm = sel.optDouble("light_emission", 0.6);
            final double brightness = sel.optDouble("glow", 1.5);
            final double squash = sel.optDouble("squash", 0.0);
            String curOri = sel.optString("orientation", "FacingCamera");
            String[] oris = new String[]{"FacingCamera", "WorldUp", "VelParallel", "VelPerp"};
            int oriIdx = 0;
            for (int i = 0; i < oris.length; i++) if (oris[i].equalsIgnoreCase(curOri)) oriIdx = i;

            box.addView(makeVfxStepperRow("LightEmission", String.format(Locale.US, "%.2f", lightEm),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"light_emission\":%.2f}", Math.max(0.0, lightEm - 0.15)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"light_emission\":%.2f}", Math.min(1.0, lightEm + 0.15)), true)));
            box.addView(makeVfxStepperRow("Brightness", String.format(Locale.US, "%.2f", brightness),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"glow\":%.2f}", Math.max(0.2, brightness - 0.25)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"glow\":%.2f}", Math.min(6.0, brightness + 0.25)), true)));
            box.addView(makeVfxStepperRow("Squash", String.format(Locale.US, "%.2f", squash),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"squash\":%.2f}", Math.max(-2.0, squash - 0.25)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"squash\":%.2f}", Math.min(2.0, squash + 0.25)), true)));

            TextView oriLbl = new TextView(this);
            oriLbl.setText("ORIENTATION");
            oriLbl.setTextColor(Color.parseColor("#888892"));
            oriLbl.setTextSize(8.5f);
            oriLbl.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            oriLbl.setPadding(0, dp(3), 0, 0);
            box.addView(oriLbl);
            box.addView(makeVfxChipRow(oris, oriIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"orientation\":\"" + oris[idx] + "\"}", true)));
        } else if (vfxStudioTab == 2) {
            // TAB 2: ROBLOX FLIPBOOK TEXTURE & SPRITESHEET SETTINGS
            JSONObject fb = sel.optJSONObject("flipbook");
            String style = fb != null ? fb.optString("style", "SoftGlow") : "SoftGlow";
            String layout = fb != null ? fb.optString("layout", "None") : "None";
            String mode = fb != null ? fb.optString("mode", "Loop") : "Loop";
            int rows = fb != null ? fb.optInt("rows", 1) : 1;
            int cols = fb != null ? fb.optInt("cols", 1) : 1;
            double fps = fb != null ? fb.optDouble("fps", 16.0) : 16.0;
            boolean startRand = fb != null && fb.optBoolean("start_random", false);
            String texName = sel.optString("texture_name", style);
            boolean hasCustom = sel.optBoolean("has_custom_texture", false);

            TextView fbInfo = new TextView(this);
            fbInfo.setText("Sheet: " + texName + " · " + layout + " (" + rows + "x" + cols + ")");
            fbInfo.setTextColor(Color.parseColor("#E0E0E8"));
            fbInfo.setTextSize(9.4f);
            fbInfo.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            fbInfo.setPadding(0, dp(2), 0, dp(4));
            box.addView(fbInfo);

            HorizontalScrollView fbActHs = new HorizontalScrollView(this);
            fbActHs.setHorizontalScrollBarEnabled(false);
            LinearLayout fbAct = new LinearLayout(this);
            fbAct.setOrientation(LinearLayout.HORIZONTAL);
            fbAct.setPadding(0, 0, 0, dp(5));
            fbAct.addView(makeMiniActionChip("Import Flipbook Sheet", true, v -> launchVfxTexturePicker(true)));
            fbAct.addView(makeSpacer(dp(4)));
            fbAct.addView(makeMiniActionChip("Sheet from Assets", false, v -> showPickVfxAssetTextureModal(true)));
            if (hasCustom) {
                fbAct.addView(makeSpacer(dp(4)));
                fbAct.addView(makeMiniActionChip("Clear", false, v -> {
                    NativeBridge.execJson("{\"cmd\":\"vfx_set_texture\",\"clear\":true}");
                    glView.reloadMesh();
                    refreshSceneUi();
                }));
            }
            fbActHs.addView(fbAct);
            box.addView(fbActHs);

            VfxEditorsView.FlipbookPreviewView fpv = new VfxEditorsView.FlipbookPreviewView(this);
            fpv.configure(style, Math.max(1, rows), Math.max(1, cols), (float) fps);
            box.addView(fpv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(96)));

            TextView lyLbl = new TextView(this);
            lyLbl.setText("FLIPBOOK LAYOUT");
            lyLbl.setTextColor(Color.parseColor("#888892"));
            lyLbl.setTextSize(8.5f);
            lyLbl.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            lyLbl.setPadding(0, dp(3), 0, 0);
            box.addView(lyLbl);
            String[] layouts = new String[]{"None", "Grid2x2", "Grid4x4", "Grid8x8"};
            int lyIdx = 0;
            for (int i = 0; i < layouts.length; i++) if (layouts[i].equalsIgnoreCase(layout)) lyIdx = i;
            box.addView(makeVfxChipRow(layouts, lyIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"flipbook\":{\"layout\":\"" + layouts[idx] + "\"}}", true)));

            TextView mdLbl = new TextView(this);
            mdLbl.setText("FLIPBOOK MODE");
            mdLbl.setTextColor(Color.parseColor("#888892"));
            mdLbl.setTextSize(8.5f);
            mdLbl.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
            box.addView(mdLbl);
            String[] modes = new String[]{"Loop", "OneShot", "PingPong", "Random"};
            int mdIdx = 0;
            for (int i = 0; i < modes.length; i++) if (modes[i].equalsIgnoreCase(mode)) mdIdx = i;
            box.addView(makeVfxChipRow(modes, mdIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"flipbook\":{\"mode\":\"" + modes[idx] + "\"}}", true)));

            box.addView(makeVfxStepperRow("Framerate", String.format(Locale.US, "%.0f fps", fps),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"flipbook\":{\"fps\":%.1f}}", Math.max(1, fps - 4)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"flipbook\":{\"fps\":%.1f}}", Math.min(60, fps + 4)), true)));

            LinearLayout srRow = new LinearLayout(this);
            srRow.setPadding(0, dp(2), 0, dp(2));
            srRow.addView(makeMiniActionChip(startRand ? "StartRandom: ON" : "StartRandom: OFF", startRand, v ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"flipbook\":{\"start_random\":" + (!startRand) + "}}", true)));
            box.addView(srRow);
        } else if (vfxStudioTab == 3) {
            // TAB 1: VFX CURVE EDITOR
            GraphEditorView gev = new GraphEditorView(this);
            gev.setMode(GraphEditorView.MODE_CURVE);
            JSONArray cv = sel.optJSONArray("curve");
            float x1 = 0.25f, y1 = 0.1f, x2 = 0.25f, y2 = 1.0f;
            if (cv != null && cv.length() >= 4) {
                x1 = (float) cv.optDouble(0, 0.25);
                y1 = (float) cv.optDouble(1, 0.10);
                x2 = (float) cv.optDouble(2, 0.25);
                y2 = (float) cv.optDouble(3, 1.00);
            }
            gev.applyPreset("Bezier", x1, y1, x2, y2);
            gev.setOnCurveChangeListener((seg, eas, cx1, cy1, cx2, cy2, commit) ->
                NativeBridge.execJson(String.format(Locale.US,
                    "{\"cmd\":\"vfx_update\",\"curve\":[%.3f,%.3f,%.3f,%.3f]}", cx1, cy1, cx2, cy2)));

            String[] cPresets = new String[]{"Linear", "EaseOut", "EaseIn", "Snap", "Overshoot"};
            float[][] cVals = new float[][]{
                {0.0f, 0.0f, 1.0f, 1.0f},
                {0.16f, 1.0f, 0.30f, 1.0f},
                {0.70f, 0.0f, 0.84f, 0.0f},
                {0.08f, 0.92f, 0.18f, 1.0f},
                {0.34f, 1.45f, 0.64f, 1.0f}
            };
            box.addView(makeVfxChipRow(cPresets, -1, idx -> {
                float[] p = cVals[idx];
                gev.applyPreset("Bezier", p[0], p[1], p[2], p[3]);
                NativeBridge.execJson(String.format(Locale.US,
                    "{\"cmd\":\"vfx_update\",\"curve\":[%.3f,%.3f,%.3f,%.3f]}", p[0], p[1], p[2], p[3]));
            }));
            box.addView(gev, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(148)));
        } else if (vfxStudioTab == 4) {
            // TAB 4: NUMBER SEQUENCE EDITOR
            String[] chNames = new String[]{"Size", "Speed", "Opacity"};
            String[] chFields = new String[]{"size_seq", "speed_seq", "opacity_seq"};
            float[] chMax = new float[]{2.5f, 2.5f, 1.2f};

            final VfxEditorsView.NumberSequenceView nsv = new VfxEditorsView.NumberSequenceView(this);
            nsv.setChannel(chNames[vfxNumSeqChannel], chMax[vfxNumSeqChannel]);
            nsv.setFromJson(sel.optJSONArray(chFields[vfxNumSeqChannel]));
            nsv.setOnSequenceChangeListener((arr, commit) ->
                NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"" + chFields[vfxNumSeqChannel] + "\":" + arr.toString() + "}"));

            box.addView(makeVfxChipRow(chNames, vfxNumSeqChannel, idx -> {
                vfxNumSeqChannel = idx;
                refreshSceneUi();
            }));

            LinearLayout seqRow = new LinearLayout(this);
            seqRow.setOrientation(LinearLayout.HORIZONTAL);
            seqRow.setPadding(0, dp(2), 0, dp(4));
            seqRow.addView(makeMiniActionChip("+Pt", true, v -> nsv.addKeypoint()));
            seqRow.addView(makeSpacer(dp(4)));
            seqRow.addView(makeMiniActionChip("-Pt", false, v -> nsv.removeSelectedKeypoint()));
            seqRow.addView(makeSpacer(dp(5)));
            seqRow.addView(makeMiniActionChip("Ramp", false, v -> nsv.applyPresetShape("ramp")));
            seqRow.addView(makeSpacer(dp(4)));
            seqRow.addView(makeMiniActionChip("Fade", false, v -> nsv.applyPresetShape("fade")));
            seqRow.addView(makeSpacer(dp(4)));
            seqRow.addView(makeMiniActionChip("Bell", false, v -> nsv.applyPresetShape("bell")));
            seqRow.addView(makeSpacer(dp(4)));
            seqRow.addView(makeMiniActionChip("Pulse", false, v -> nsv.applyPresetShape("pulse")));
            HorizontalScrollView sHs = new HorizontalScrollView(this);
            sHs.setHorizontalScrollBarEnabled(false);
            sHs.addView(seqRow);
            box.addView(sHs);
            box.addView(nsv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(126)));
        } else if (vfxStudioTab == 5) {
            // TAB 5: COLOR SEQUENCE (COLORRAMP) EDITOR
            final VfxEditorsView.ColorSequenceView csv = new VfxEditorsView.ColorSequenceView(this);
            csv.setFromJson(sel.optJSONArray("color_seq"));
            csv.setListener(new VfxEditorsView.ColorSequenceView.OnColorSeqListener() {
                @Override public void onStopSelected(int index, float r, float g, float b) {}
                @Override public void onColorSeqChanged(JSONArray stopsJson, boolean commit) {
                    NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"color_seq\":" + stopsJson.toString() + "}");
                }
            });

            LinearLayout cAct = new LinearLayout(this);
            cAct.setOrientation(LinearLayout.HORIZONTAL);
            cAct.setPadding(0, dp(2), 0, dp(4));
            cAct.addView(makeMiniActionChip("Pick Color", true, v -> {
                float[] rgb = csv.getSelectedRgb();
                showColorPickerModal("VFX Color Stop", rgb[0], rgb[1], rgb[2], (nr, ng, nb) ->
                    csv.setSelectedColor(nr, ng, nb, true));
            }));
            cAct.addView(makeSpacer(dp(4)));
            cAct.addView(makeMiniActionChip("+Stop", false, v -> csv.addStop()));
            cAct.addView(makeSpacer(dp(4)));
            cAct.addView(makeMiniActionChip("-Stop", false, v -> csv.removeSelectedStop()));
            box.addView(cAct);

            box.addView(csv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(62)));
            String[] pals = new String[]{"Fire", "Plasma", "Ice", "Toxic", "Gold"};
            box.addView(makeVfxChipRow(pals, -1, idx -> csv.applyPalette(pals[idx].toLowerCase(Locale.US))));
        } else if (vfxStudioTab == 6) {
            // TAB 6: BLENDER-STYLE VFX NODE GRAPH
            TextView hint = new TextView(this);
            hint.setText("Drag nodes · Tap node to bypass");
            hint.setTextColor(Color.parseColor("#9A9AA4"));
            hint.setTextSize(9.0f);
            hint.setTypeface(Typeface.MONOSPACE);
            hint.setPadding(0, 0, 0, dp(3));
            box.addView(hint);

            VfxEditorsView.VfxNodeGraphView ngv = new VfxEditorsView.VfxNodeGraphView(this);
            ngv.setFromJson(nodes);
            ngv.setListener(new VfxEditorsView.VfxNodeGraphView.OnNodeActionListener() {
                @Override public void onToggleNode(int nodeId) {
                    NativeBridge.execJson("{\"cmd\":\"vfx_update\",\"action\":\"toggle_node\",\"node_id\":" + nodeId + "}");
                }
                @Override public void onMoveNode(int nodeId, float x, float y) {
                    NativeBridge.execJson(String.format(Locale.US,
                        "{\"cmd\":\"vfx_update\",\"action\":\"move_node\",\"node_id\":%d,\"x\":%.1f,\"y\":%.1f}", nodeId, x, y));
                }
            });
            box.addView(ngv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(168)));
        } else if (vfxStudioTab == 7) {
            // TAB 7: SIMULATION FORCE FIELDS
            JSONObject ff = sel.optJSONObject("forces");
            JSONArray gv = ff != null ? ff.optJSONArray("grav") : null;
            JSONArray wd = ff != null ? ff.optJSONArray("wind") : null;
            final double gy = gv != null ? gv.optDouble(1, 1.5) : 1.5;
            final double wx = wd != null ? wd.optDouble(0, 0.0) : 0.0;
            final double wz = wd != null ? wd.optDouble(2, 0.0) : 0.0;
            final double vx = ff != null ? ff.optDouble("vortex", 0.0) : 0.0;
            final double tb = ff != null ? ff.optDouble("turb", 0.5) : 0.5;
            final double dg = ff != null ? ff.optDouble("drag", 0.2) : 0.2;
            final double at = ff != null ? ff.optDouble("attract", 0.0) : 0.0;
            final boolean bounce = ff != null && ff.optBoolean("floor_bounce", false);

            box.addView(makeVfxStepperRow("Gravity Y", String.format(Locale.US, "%.1f", gy),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"grav_y\":%.1f}}", gy - 1.5), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"grav_y\":%.1f}}", gy + 1.5), true)));
            box.addView(makeVfxStepperRow("Wind X", String.format(Locale.US, "%.1f", wx),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"wind_x\":%.1f}}", wx - 1.0), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"wind_x\":%.1f}}", wx + 1.0), true)));
            box.addView(makeVfxStepperRow("Wind Z", String.format(Locale.US, "%.1f", wz),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"wind_z\":%.1f}}", wz - 1.0), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"wind_z\":%.1f}}", wz + 1.0), true)));
            box.addView(makeVfxStepperRow("Vortex", String.format(Locale.US, "%.1f", vx),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"vortex\":%.1f}}", vx - 1.5), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"vortex\":%.1f}}", vx + 1.5), true)));
            box.addView(makeVfxStepperRow("Turbulence", String.format(Locale.US, "%.2f", tb),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"turb\":%.2f}}", Math.max(0, tb - 0.3)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"turb\":%.2f}}", Math.min(6, tb + 0.3)), true)));
            box.addView(makeVfxStepperRow("Drag", String.format(Locale.US, "%.2f", dg),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"drag\":%.2f}}", Math.max(0, dg - 0.2)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"drag\":%.2f}}", Math.min(4, dg + 0.2)), true)));
            box.addView(makeVfxStepperRow("Attractor", String.format(Locale.US, "%.1f", at),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"attract\":%.1f}}", at - 1.5), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"forces\":{\"attract\":%.1f}}", at + 1.5), true)));

            LinearLayout bRow = new LinearLayout(this);
            bRow.setPadding(0, dp(4), 0, dp(2));
            bRow.addView(makeMiniActionChip(bounce ? "Floor Bounce: ON" : "Floor Bounce: OFF", bounce, v ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"forces\":{\"floor_bounce\":" + (!bounce) + "}}", true)));
            box.addView(bRow);
        } else {
            // TAB 7: BLENDER COMPOSITOR
            boolean cEn = comp != null && comp.optBoolean("enabled", false);
            String cPre = comp != null ? comp.optString("preset", "Neutral") : "Neutral";
            final double ex = comp != null ? comp.optDouble("exposure", 1.0) : 1.0;
            final double ct = comp != null ? comp.optDouble("contrast", 1.0) : 1.0;
            final double sa = comp != null ? comp.optDouble("saturation", 1.0) : 1.0;
            final double bl = comp != null ? comp.optDouble("bloom", 0.35) : 0.35;
            final double vg = comp != null ? comp.optDouble("vignette", 0.0) : 0.0;

            LinearLayout topRow = new LinearLayout(this);
            topRow.setPadding(0, dp(2), 0, dp(4));
            topRow.addView(makeMiniActionChip(cEn ? "Compositor: ON" : "Compositor: OFF", cEn, v ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"compositor\":{\"enabled\":" + (!cEn) + "}}", true)));
            box.addView(topRow);

            String[] looks = new String[]{"Neutral", "Cinematic", "Neon", "Anime", "Noir"};
            int lkIdx = -1;
            for (int i = 0; i < looks.length; i++) if (cPre.toLowerCase(Locale.US).contains(looks[i].toLowerCase(Locale.US))) lkIdx = i;
            box.addView(makeVfxChipRow(looks, lkIdx, idx ->
                sendVfxNodeCmd("{\"cmd\":\"vfx_update\",\"action\":\"comp_preset\",\"preset\":\"" + looks[idx].toLowerCase(Locale.US) + "\"}", true)));

            box.addView(makeVfxStepperRow("Bloom", String.format(Locale.US, "%.2f", bl),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"bloom\":%.2f}}", Math.max(0, bl - 0.15)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"bloom\":%.2f}}", Math.min(2.5, bl + 0.15)), true)));
            box.addView(makeVfxStepperRow("Exposure", String.format(Locale.US, "%.2f", ex),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"exposure\":%.2f}}", Math.max(0.3, ex - 0.1)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"exposure\":%.2f}}", Math.min(3.0, ex + 0.1)), true)));
            box.addView(makeVfxStepperRow("Contrast", String.format(Locale.US, "%.2f", ct),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"contrast\":%.2f}}", Math.max(0.4, ct - 0.1)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"contrast\":%.2f}}", Math.min(2.2, ct + 0.1)), true)));
            box.addView(makeVfxStepperRow("Saturation", String.format(Locale.US, "%.2f", sa),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"saturation\":%.2f}}", Math.max(0.0, sa - 0.15)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"saturation\":%.2f}}", Math.min(2.5, sa + 0.15)), true)));
            box.addView(makeVfxStepperRow("Vignette", String.format(Locale.US, "%.2f", vg),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"vignette\":%.2f}}", Math.max(0.0, vg - 0.1)), true),
                () -> sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"vignette\":%.2f}}", Math.min(1.0, vg + 0.1)), true)));

            String[] tints = new String[]{"Clean", "Warm", "Cool", "Emerald", "Magenta"};
            double[][] tRgb = new double[][]{{1.0,1.0,1.0},{1.12,1.02,0.90},{0.90,1.02,1.15},{0.90,1.14,0.96},{1.14,0.92,1.12}};
            box.addView(makeVfxChipRow(tints, -1, idx -> {
                double[] t = tRgb[idx];
                sendVfxNodeCmd(String.format(Locale.US, "{\"cmd\":\"vfx_update\",\"compositor\":{\"tint\":[%.2f,%.2f,%.2f]}}", t[0], t[1], t[2]), true);
            }));
        }
    }

    @Override protected void onDestroy() { super.onDestroy(); if (mcpBridge != null) mcpBridge.shutdown(); }

    @Override protected void onResume() { super.onResume(); applyImmersiveFullscreen(); if (glView != null) glView.onResume(); }
    @Override protected void onPause() { saveCurrentProjectSilently(); super.onPause(); uiHandler.removeCallbacks(playbackUiTicker); if (glView != null) glView.onPause(); }

    private int dp(int v) { return Math.round(v * getResources().getDisplayMetrics().density); }
}
