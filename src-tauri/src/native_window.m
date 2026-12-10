#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern void saptac_native_request(const char *command, const char *json);

static NSString *DefaultModel = @"large-v3-turbo-q8_0";

static void Request(const char *command, id payload) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:payload options:NSJSONWritingFragmentsAllowed error:nil];
    NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    if (json) saptac_native_request(command, json.UTF8String);
}

static NSString *Text(id value) {
    return [value isKindOfClass:NSString.class] ? value : @"";
}

static NSTextField *Label(NSString *text, NSFont *font, NSColor *color) {
    NSTextField *label = [NSTextField labelWithString:text];
    label.font = font;
    label.textColor = color;
    label.lineBreakMode = NSLineBreakByTruncatingMiddle;
    return label;
}

static NSStackView *Row(NSArray<NSView *> *views) {
    NSStackView *row = [NSStackView stackViewWithViews:views];
    row.orientation = NSUserInterfaceLayoutOrientationHorizontal;
    row.alignment = NSLayoutAttributeCenterY;
    row.spacing = 8;
    return row;
}

static NSView *Spacer(void) {
    NSView *view = [NSView new];
    [view setContentHuggingPriority:NSLayoutPriorityDefaultLow
                   forOrientation:NSLayoutConstraintOrientationHorizontal];
    return view;
}

static NSArray<NSString *> *MediaExtensions(void) {
    return @[@"mp4", @"mov", @"m4v", @"mp3", @"m4a", @"wav", @"aac", @"flac"];
}

static NSString *MediaError(NSURL *url) {
    NSNumber *regularFile = nil;
    [url getResourceValue:&regularFile forKey:NSURLIsRegularFileKey error:nil];
    if (!regularFile.boolValue) return @"Choose one video or audio file.";
    NSString *ext = url.pathExtension.lowercaseString;
    UTType *type = ext.length ? [UTType typeWithFilenameExtension:ext] : nil;
    if ([MediaExtensions() containsObject:ext] || [type conformsToType:UTTypeMovie] ||
        [type conformsToType:UTTypeAudio]) return nil;
    return @"Choose a video or audio file, such as MP4, MOV, or WAV.";
}

static NSArray<NSURL *> *DraggedFiles(id<NSDraggingInfo> info) {
    return [info.draggingPasteboard
        readObjectsForClasses:@[NSURL.class]
        options:@{ NSPasteboardURLReadingFileURLsOnlyKey: @YES }];
}

@class SaptacController;

@interface SaptacDropView : NSView <NSDraggingDestination>
@property (nonatomic, weak) SaptacController *controller;
@end

@interface SaptacFileButton : NSButton <NSDraggingSource>
@property (nonatomic, strong) NSURL *fileURL;
@property (nonatomic, weak) NSView *dragSurface;
@end

@implementation SaptacFileButton
- (void)mouseDown:(NSEvent *)event {
    if (!self.fileURL || !self.enabled) {
        [super mouseDown:event];
        return;
    }
    NSEvent *next;
    do {
        next = [self.window nextEventMatchingMask:NSEventMaskLeftMouseDragged | NSEventMaskLeftMouseUp];
        if (!next) return;
        if (next.type == NSEventTypeLeftMouseUp) {
            NSPoint point = [self.dragSurface convertPoint:next.locationInWindow fromView:nil];
            if (NSPointInRect(point, self.dragSurface.bounds)) [self performClick:self];
            return;
        }
    } while (fabs(next.locationInWindow.x - event.locationInWindow.x) < 4 &&
             fabs(next.locationInWindow.y - event.locationInWindow.y) < 4);
    NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:self.fileURL];
    NSPoint point = [self convertPoint:next.locationInWindow fromView:nil];
    NSImage *icon = [NSWorkspace.sharedWorkspace iconForFile:self.fileURL.path];
    [item setDraggingFrame:NSMakeRect(point.x - 16, point.y - 16, 32, 32) contents:icon];
    [self beginDraggingSessionWithItems:@[item] event:event source:self];
}

- (NSDragOperation)draggingSession:(NSDraggingSession *)session
    sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    return NSDragOperationCopy;
}
@end

@interface SaptacFilePanel : NSBox
@property (nonatomic, weak) SaptacFileButton *exportButton;
@end

@implementation SaptacFilePanel
- (NSView *)hitTest:(NSPoint)point {
    NSView *hit = [super hitTest:point];
    if (hit && self.exportButton.fileURL && !self.exportButton.isHiddenOrHasHiddenAncestor) {
        return self.exportButton;
    }
    return hit;
}
@end

@interface SaptacController : NSWindowController <NSWindowDelegate, NSOpenSavePanelDelegate>
@property (nonatomic, strong) NSURL *source;
@property (nonatomic, strong) NSURL *result;
@property (nonatomic, strong) NSURL *destination;
@property (nonatomic, copy) NSArray<NSDictionary *> *jobs;
@property (nonatomic) BOOL busy;
- (void)showDropTarget:(BOOL)highlight error:(NSString *)error;
- (void)selectSource:(NSURL *)source;
- (void)receive:(NSString *)event payload:(id)payload;
@end

@implementation SaptacDropView
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)sender {
    if (self.controller.busy || [sender.draggingSource isKindOfClass:SaptacFileButton.class]) {
        return NSDragOperationNone;
    }
    NSArray<NSURL *> *urls = DraggedFiles(sender);
    NSString *error = urls.count == 1 ? MediaError(urls.firstObject) : @"Drop one video or audio file at a time.";
    [self.controller showDropTarget:YES error:error];
    return error ? NSDragOperationNone : NSDragOperationCopy;
}
- (void)draggingExited:(id<NSDraggingInfo>)sender {
    [self.controller showDropTarget:NO error:nil];
}
- (void)draggingEnded:(id<NSDraggingInfo>)sender {
    [self.controller showDropTarget:NO error:nil];
}
- (BOOL)performDragOperation:(id<NSDraggingInfo>)sender {
    [self.controller showDropTarget:NO error:nil];
    NSArray<NSURL *> *urls = DraggedFiles(sender);
    if (self.controller.busy || urls.count != 1 || MediaError(urls.firstObject)) return NO;
    [self.controller selectSource:urls.firstObject];
    return YES;
}
@end

@implementation SaptacController {
    NSStackView *_stack;
    NSButton *_change;
    NSButton *_primary;
    NSButton *_finder;
    NSButton *_options;
    SaptacFileButton *_srt;
    NSImageView *_illustration;
    NSTextField *_heading;
    NSTextField *_intakeHint;
    SaptacFilePanel *_filePanel;
    NSStackView *_sourceRow;
    NSStackView *_resultRow;
    NSTextField *_sourceName;
    NSTextField *_summary;
    NSTextField *_status;
    NSProgressIndicator *_progress;
    NSPopUpButton *_model;
    NSPopUpButton *_language;
    NSPopUpButton *_script;
    NSPopUpButton *_words;
    NSButton *_folder;
    NSAlert *_settings;
    NSNumber *_resultJobID;
    BOOL _previewPending;
    NSDictionary *_previewContent;
    NSTextView *_previewText;
    BOOL _cancelling;
    BOOL _saving;
}

- (void)addFullWidth:(NSView *)view {
    [_stack addArrangedSubview:view];
    [view.widthAnchor constraintEqualToAnchor:_stack.widthAnchor].active = YES;
}

- (instancetype)init {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 560, 238)
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                  NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    self = [super initWithWindow:window];
    if (!self) return nil;
    window.title = @"Saptac";
    window.contentMinSize = NSMakeSize(500, 230);
    window.delegate = self;
    window.excludedFromWindowsMenu = NO;
    [window center];
    [window setFrameAutosaveName:@"Saptac Native Window"];

    SaptacDropView *content = [SaptacDropView new];
    content.controller = self;
    [content registerForDraggedTypes:@[NSPasteboardTypeFileURL]];
    window.contentView = content;

    _stack = [NSStackView new];
    _stack.orientation = NSUserInterfaceLayoutOrientationVertical;
    _stack.alignment = NSLayoutAttributeLeading;
    _stack.spacing = 12;
    _stack.translatesAutoresizingMaskIntoConstraints = NO;
    [content addSubview:_stack];
    [NSLayoutConstraint activateConstraints:@[
        [_stack.leadingAnchor constraintEqualToAnchor:content.leadingAnchor constant:28],
        [_stack.trailingAnchor constraintEqualToAnchor:content.trailingAnchor constant:-28],
        [_stack.topAnchor constraintEqualToAnchor:content.topAnchor constant:28],
    ]];
    [self buildControls];
    [self refresh];
    Request("history", @{});
    return self;
}

- (void)buildControls {
    NSImage *icon = [NSImage imageWithSystemSymbolName:@"captions.bubble"
                                           accessibilityDescription:nil];
    _illustration = [NSImageView imageViewWithImage:icon];
    _illustration.symbolConfiguration = [NSImageSymbolConfiguration
        configurationWithPointSize:24 weight:NSFontWeightRegular];
    _heading = Label(@"Create subtitles", [NSFont systemFontOfSize:22 weight:NSFontWeightSemibold],
                      NSColor.labelColor);
    _options = [self utilityButton:@"slider.horizontal.3" label:@"Subtitle Options" action:@selector(options:)];
    NSButton *recent = [self utilityButton:@"clock.arrow.circlepath" label:@"Recent Jobs" action:@selector(recent:)];
    [self addFullWidth:Row(@[_illustration, _heading, Spacer(), _options, recent])];
    _intakeHint = Label(@"For CapCut, open the video exported from your edit.",
                        [NSFont systemFontOfSize:13], NSColor.secondaryLabelColor);
    [_stack addArrangedSubview:_intakeHint];
    [_stack setCustomSpacing:20 afterView:_intakeHint];

    _sourceName = Label(@"Drop a video or audio file here", [NSFont systemFontOfSize:13],
                        NSColor.labelColor);
    [_sourceName setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                          forOrientation:NSLayoutConstraintOrientationHorizontal];
    NSImageView *sourceIcon = [NSImageView imageViewWithImage:
        [NSImage imageWithSystemSymbolName:@"film" accessibilityDescription:nil]];
    sourceIcon.contentTintColor = NSColor.systemBlueColor;
    _sourceRow = Row(@[sourceIcon, _sourceName, Spacer()]);

    _srt = [[SaptacFileButton alloc] initWithFrame:NSZeroRect];
    _srt.bordered = NO;
    _srt.target = self;
    _srt.action = @selector(previewResult:);
    _srt.image = [NSImage imageWithSystemSymbolName:@"doc.text" accessibilityDescription:nil];
    _srt.imagePosition = NSImageLeading;
    _srt.contentTintColor = NSColor.labelColor;
    _srt.cell.lineBreakMode = NSLineBreakByTruncatingMiddle;
    [_srt setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                   forOrientation:NSLayoutConstraintOrientationHorizontal];

    _filePanel = [SaptacFilePanel new];
    _filePanel.exportButton = _srt;
    _srt.dragSurface = _filePanel;
    _filePanel.boxType = NSBoxCustom;
    _filePanel.borderWidth = 1;
    _filePanel.cornerRadius = 10;
    _filePanel.contentViewMargins = NSZeroSize;
    _resultRow = Row(@[_srt, Spacer()]);
    NSView *file = _filePanel.contentView;
    for (NSStackView *row in @[_sourceRow, _resultRow]) {
        row.translatesAutoresizingMaskIntoConstraints = NO;
        [file addSubview:row];
        [NSLayoutConstraint activateConstraints:@[
            [row.leadingAnchor constraintEqualToAnchor:file.leadingAnchor constant:14],
            [row.trailingAnchor constraintEqualToAnchor:file.trailingAnchor constant:-14],
            [row.centerYAnchor constraintEqualToAnchor:file.centerYAnchor],
        ]];
    }
    [_filePanel.heightAnchor constraintEqualToConstant:54].active = YES;
    [self addFullWidth:_filePanel];

    _model = [self popup:@[@"Large v3 Turbo Q8", @"Large v3 Turbo", @"Large v3",
                           @"Serbian Large v3 (Sagicc)", @"Serbian Large v3 (CMB)",
                           @"Serbian Medium (FLEURS)", @"Medium", @"Small"]
                      values:@[DefaultModel, @"large-v3-turbo", @"large-v3",
                               @"large-v3-sr-sagicc", @"large-v3-sr-cmb",
                               @"medium-sr-fleurs", @"medium", @"small"]];
    _model.accessibilityLabel = @"Speech model";
    _language = [self popup:@[@"Serbian", @"Croatian", @"Bosnian", @"English", @"Detect automatically"]
                         values:@[@"sr", @"hr", @"bs", @"en", @"auto"]];
    _language.accessibilityLabel = @"Spoken language";
    _script = [self popup:@[@"Latin", @"Keep original"] values:@[@"latin", @"auto"]];
    _script.accessibilityLabel = @"Writing system";
    _words = [self popup:@[@"1", @"2", @"3", @"4", @"5", @"6", @"7", @"8"]
                      values:@[@"1", @"2", @"3", @"4", @"5", @"6", @"7", @"8"]];
    _words.accessibilityLabel = @"Words per caption";
    [_words selectItemAtIndex:2];
    _summary = Label(@"", [NSFont systemFontOfSize:12], NSColor.secondaryLabelColor);
    [_stack addArrangedSubview:_summary];

    _status = [NSTextField wrappingLabelWithString:@""];
    _status.font = [NSFont systemFontOfSize:12];
    _status.maximumNumberOfLines = 2;
    [self addFullWidth:_status];

    _progress = [NSProgressIndicator new];
    _progress.style = NSProgressIndicatorStyleBar;
    _progress.minValue = 0;
    _progress.maxValue = 100;
    _progress.accessibilityLabel = @"Subtitle creation progress";
    [_progress.heightAnchor constraintEqualToConstant:12].active = YES;
    [self addFullWidth:_progress];

    _change = [NSButton buttonWithTitle:@"Change File…" target:self action:@selector(choose:)];
    _change.bordered = NO;
    _finder = [NSButton buttonWithTitle:@"Show in Finder" target:self action:@selector(reveal:)];
    _finder.bordered = NO;
    _primary = [NSButton buttonWithTitle:@"Choose File…" target:self action:@selector(choose:)];
    NSStackView *footer = Row(@[_change, Spacer(), _finder, _primary]);
    footer.translatesAutoresizingMaskIntoConstraints = NO;
    NSView *content = self.window.contentView;
    [content addSubview:footer];
    [NSLayoutConstraint activateConstraints:@[
        [footer.leadingAnchor constraintEqualToAnchor:_stack.leadingAnchor],
        [footer.trailingAnchor constraintEqualToAnchor:_stack.trailingAnchor],
        [footer.bottomAnchor constraintEqualToAnchor:content.bottomAnchor constant:-24],
        [_stack.bottomAnchor constraintLessThanOrEqualToAnchor:footer.topAnchor constant:-12],
    ]];
}

- (NSButton *)utilityButton:(NSString *)symbol label:(NSString *)label action:(SEL)action {
    NSImage *image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:label];
    NSButton *button = [NSButton buttonWithImage:image target:self action:action];
    button.bordered = NO;
    button.contentTintColor = NSColor.secondaryLabelColor;
    button.toolTip = label;
    button.accessibilityLabel = label;
    [button.widthAnchor constraintEqualToConstant:30].active = YES;
    [button.heightAnchor constraintEqualToConstant:28].active = YES;
    return button;
}

- (NSPopUpButton *)popup:(NSArray<NSString *> *)titles values:(NSArray<NSString *> *)values {
    NSPopUpButton *button = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
    [button addItemsWithTitles:titles];
    for (NSUInteger i = 0; i < titles.count; i++) [button itemAtIndex:i].representedObject = values[i];
    return button;
}

- (void)showDropTarget:(BOOL)highlight error:(NSString *)error {
    NSColor *tint = error ? NSColor.systemRedColor :
        (self.result && !highlight ? NSColor.systemGreenColor : NSColor.systemBlueColor);
    _filePanel.fillColor = [tint colorWithAlphaComponent:highlight ? 0.20 : 0.10];
    _filePanel.borderColor = [tint colorWithAlphaComponent:highlight ? 0.65 : 0.24];
    _sourceName.textColor = NSColor.labelColor;
    _sourceName.stringValue = highlight ? (error ?: @"Drop to open this file") :
        (self.source.lastPathComponent ?: @"Drop a video or audio file here");
    _sourceRow.hidden = self.result != nil && !highlight;
    _resultRow.hidden = !self.result || highlight;
}

- (void)selectSource:(NSURL *)source {
    self.source = source;
    self.result = nil;
    _resultJobID = nil;
    _status.stringValue = @"";
    [self refresh];
}

- (void)refresh {
    [self showDropTarget:NO error:nil];
    _heading.stringValue = self.result ? @"Subtitles ready" :
        (self.busy ? @"Creating subtitles…" : @"Create subtitles");
    _illustration.image = [NSImage imageWithSystemSymbolName:
        (self.result ? @"checkmark.circle.fill" : @"captions.bubble") accessibilityDescription:nil];
    _illustration.contentTintColor = self.result ? NSColor.systemGreenColor : NSColor.systemBlueColor;
    _intakeHint.hidden = self.source != nil;
    _sourceName.toolTip = self.source.path;
    _change.title = self.result ? @"Open Another File…" : @"Change File…";
    _change.hidden = !self.source || self.busy;
    _finder.hidden = !self.result;
    _primary.title = self.busy ? @"Cancel" :
        (self.result ? @"Preview…" : (self.source ? @"Create Subtitles" : @"Choose File…"));
    _primary.action = self.busy ? @selector(cancelJob:) :
        (self.result ? @selector(previewResult:) : (self.source ? @selector(create:) : @selector(choose:)));
    _primary.enabled = !_cancelling && !_saving;
    _primary.keyEquivalent = !_primary.enabled ? @"" : (self.busy ? @"\e" : @"\r");
    _options.enabled = !self.busy;
    _summary.stringValue = [NSString stringWithFormat:@"%@ · %@ · SRT",
                            _language.titleOfSelectedItem, _script.titleOfSelectedItem];
    _summary.hidden = self.result != nil || self.busy;
    _status.hidden = !_status.stringValue.length;
    _progress.hidden = !self.busy;
    _srt.fileURL = self.result;
    _srt.title = self.result.lastPathComponent ?: @"";
    _srt.toolTip = self.result ? @"Drag the SRT into CapCut, or click to preview it." : nil;
    _filePanel.toolTip = self.result ? @"Drag anywhere on this panel to export the SRT." : nil;
    _srt.accessibilityLabel = self.result.lastPathComponent;
    _srt.accessibilityHelp = @"Preview the transcription and SRT.";
}

- (void)choose:(id)sender {
    if (self.busy || self.window.attachedSheet) return;
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    NSMutableArray<UTType *> *types = [NSMutableArray arrayWithArray:@[UTTypeMovie, UTTypeAudio]];
    for (NSString *ext in MediaExtensions()) {
        UTType *type = [UTType typeWithFilenameExtension:ext];
        if (type) [types addObject:type];
    }
    panel.allowedContentTypes = types;
    panel.delegate = self;
    panel.allowsMultipleSelection = NO;
    [panel beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse response) {
        if (response == NSModalResponseOK) [self selectSource:panel.URL];
    }];
}

- (BOOL)panel:(id)sender validateURL:(NSURL *)url error:(NSError **)error {
    NSString *message = MediaError(url);
    if (!message) return YES;
    if (error) {
        *error = [NSError errorWithDomain:@"SaptacMedia" code:1 userInfo:@{NSLocalizedDescriptionKey: message}];
    }
    return NO;
}

- (void)cancelJob:(id)sender {
    if (!self.busy || _cancelling || _saving) return;
    _cancelling = YES;
    _status.stringValue = @"Stopping…";
    _progress.indeterminate = YES;
    [_progress startAnimation:nil];
    [self refresh];
    Request("cancel", @{});
}

- (void)create:(id)sender {
    if (!self.source || self.busy) return;
    self.busy = YES;
    self.result = nil;
    _status.textColor = NSColor.secondaryLabelColor;
    _status.stringValue = @"Preparing…";
    _progress.indeterminate = YES;
    [_progress startAnimation:nil];
    [self refresh];
    Request("create", @{
        @"input_path": self.source.path,
        @"output_dir": (self.destination ?: self.source.URLByDeletingLastPathComponent).path,
        @"model": _model.selectedItem.representedObject,
        @"language_code": _language.selectedItem.representedObject,
        @"language_label": _language.titleOfSelectedItem,
        @"script": _script.selectedItem.representedObject,
        @"max_words_per_caption": @(_words.titleOfSelectedItem.integerValue),
    });
}

- (void)options:(id)sender {
    if (self.window.attachedSheet || self.busy) return;
    _settings = [NSAlert new];
    _settings.messageText = @"Subtitle Options";
    [_settings addButtonWithTitle:@"Done"];
    if (self.result) [_settings addButtonWithTitle:@"Create Again"];
    _folder = [NSButton buttonWithTitle:@"Choose Folder…" target:self action:@selector(chooseFolder:)];
    NSButton *reset = [NSButton buttonWithTitle:@"Reset" target:self action:@selector(resetFolder:)];
    NSArray<NSString *> *labels = @[@"Speech model", @"Spoken language", @"Writing system",
                                     @"Words per caption", @"Save subtitles in"];
    NSArray<NSView *> *controls = @[_model, _language, _script, _words, Row(@[_folder, reset])];
    NSMutableArray *rows = [NSMutableArray array];
    for (NSUInteger i = 0; i < labels.count; i++) {
        [rows addObject:@[Label(labels[i], [NSFont systemFontOfSize:13], NSColor.labelColor), controls[i]]];
    }
    NSGridView *grid = [NSGridView gridViewWithViews:rows];
    grid.rowSpacing = 8;
    grid.columnSpacing = 12;
    grid.frame = NSMakeRect(0, 0, 380, 156);
    _settings.accessoryView = grid;
    [self updateFolderTitle];
    [_settings beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse response) {
        self->_settings = nil;
        [self refresh];
        if (response == NSAlertSecondButtonReturn) [self create:nil];
    }];
}

- (void)chooseFolder:(id)sender {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.canChooseDirectories = YES;
    panel.canChooseFiles = NO;
    panel.canCreateDirectories = YES;
    [panel beginSheetModalForWindow:_settings.window completionHandler:^(NSModalResponse response) {
        if (response == NSModalResponseOK) {
            self.destination = panel.URL;
            [self updateFolderTitle];
        }
    }];
}

- (void)resetFolder:(id)sender {
    self.destination = nil;
    [self updateFolderTitle];
}

- (void)updateFolderTitle {
    _folder.title = self.destination.lastPathComponent ?: @"Same as source…";
    _folder.toolTip = self.destination.path;
}

- (void)reveal:(id)sender {
    if (self.result) [self revealURL:self.result];
}

- (void)revealURL:(NSURL *)url {
    if ([NSFileManager.defaultManager fileExistsAtPath:url.path]) {
        [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[url]];
    } else {
        [self showError:@"This subtitle file was moved or deleted."];
    }
}

- (void)recent:(NSButton *)sender {
    NSMenu *menu = [NSMenu new];
    menu.autoenablesItems = NO;
    if (!self.jobs.count) {
        NSMenuItem *empty = [menu addItemWithTitle:@"No recent jobs" action:nil keyEquivalent:@""];
        empty.enabled = NO;
    }
    for (NSDictionary *job in self.jobs) {
        NSString *name = Text(job[@"input_path"]).lastPathComponent;
        NSString *path = Text(job[@"output_path"]);
        if (path.length) {
            NSMenuItem *item = [menu addItemWithTitle:name action:nil keyEquivalent:@""];
            NSMenu *actions = [NSMenu new];
            NSMenuItem *preview = [actions addItemWithTitle:@"Preview…" action:@selector(previewHistory:)
                                              keyEquivalent:@""];
            preview.target = self;
            preview.representedObject = job[@"id"];
            if (![job[@"output_replaced"] boolValue]) {
                NSMenuItem *finder = [actions addItemWithTitle:@"Show in Finder" action:@selector(revealHistory:)
                                                 keyEquivalent:@""];
                finder.target = self;
                finder.representedObject = path;
            }
            item.submenu = actions;
        } else {
            NSMenuItem *item = [menu addItemWithTitle:[NSString stringWithFormat:@"%@ — %@",
                name, Text(job[@"status"]).capitalizedString] action:@selector(historyError:) keyEquivalent:@""];
            item.target = self;
            item.representedObject = job;
        }
    }
    [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(0, -4) inView:sender];
}

- (void)revealHistory:(NSMenuItem *)item {
    [self revealURL:[NSURL fileURLWithPath:item.representedObject]];
}

- (void)previewResult:(id)sender {
    [self requestPreview:_resultJobID];
}

- (void)previewHistory:(NSMenuItem *)item {
    [self requestPreview:item.representedObject];
}

- (void)requestPreview:(NSNumber *)jobID {
    if (!jobID || _previewPending || self.window.attachedSheet) return;
    _previewPending = YES;
    Request("preview", jobID);
}

- (void)showPreview:(NSDictionary *)payload {
    _previewContent = payload;
    NSAlert *preview = [NSAlert new];
    preview.messageText = @"Subtitle Preview";
    preview.informativeText = Text(payload[@"filename"]);
    [preview addButtonWithTitle:@"Done"];
    NSView *accessory = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 410, 238)];
    NSSegmentedControl *mode = [NSSegmentedControl segmentedControlWithLabels:@[@"Transcription", @"SRT"]
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(previewModeChanged:)];
    mode.selectedSegment = Text(payload[@"transcript"]).length ? 0 : 1;
    NSScrollView *scroll = [NSTextView scrollableTextView];
    scroll.borderType = NSBezelBorder;
    _previewText = (NSTextView *)scroll.documentView;
    _previewText.editable = NO;
    _previewText.selectable = YES;
    _previewText.textContainerInset = NSMakeSize(9, 9);
    for (NSView *view in @[mode, scroll]) {
        view.translatesAutoresizingMaskIntoConstraints = NO;
        [accessory addSubview:view];
    }
    [NSLayoutConstraint activateConstraints:@[
        [mode.topAnchor constraintEqualToAnchor:accessory.topAnchor],
        [mode.centerXAnchor constraintEqualToAnchor:accessory.centerXAnchor],
        [scroll.topAnchor constraintEqualToAnchor:mode.bottomAnchor constant:8],
        [scroll.leadingAnchor constraintEqualToAnchor:accessory.leadingAnchor],
        [scroll.trailingAnchor constraintEqualToAnchor:accessory.trailingAnchor],
        [scroll.bottomAnchor constraintEqualToAnchor:accessory.bottomAnchor],
    ]];
    [self previewModeChanged:mode];
    preview.accessoryView = accessory;
    [preview beginSheetModalForWindow:self.window completionHandler:^(NSModalResponse __unused response) {
        self->_previewText = nil;
        self->_previewContent = nil;
    }];
}

- (void)previewModeChanged:(NSSegmentedControl *)sender {
    BOOL srt = sender.selectedSegment == 1;
    NSString *text = Text(_previewContent[srt ? @"srt" : @"transcript"]);
    NSString *srtUnavailable = [_previewContent[@"output_replaced"] boolValue] ?
        @"A later job replaced this SRT. The saved transcription is still available." : @"The SRT file is unavailable.";
    _previewText.string = text.length ? text :
        (srt ? srtUnavailable : @"No transcription text is available.");
    _previewText.font = srt ? [NSFont monospacedSystemFontOfSize:12 weight:NSFontWeightRegular] :
        [NSFont systemFontOfSize:13];
    _previewText.accessibilityLabel = srt ? @"SRT contents" : @"Transcription";
    [_previewText scrollRangeToVisible:NSMakeRange(0, 0)];
}

- (void)historyError:(NSMenuItem *)item {
    NSDictionary *job = item.representedObject;
    NSString *error = Text(job[@"error_message"]);
    if ([job[@"status"] isEqual:@"cancelled"]) error = @"This job was cancelled before subtitles were saved.";
    [self showError:error.length ? error : @"This job has no saved subtitles."];
}

- (void)showError:(NSString *)message {
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"Saptac";
    alert.informativeText = message;
    [alert addButtonWithTitle:@"OK"];
    [alert beginSheetModalForWindow:self.window completionHandler:nil];
}

- (void)receive:(NSString *)event payload:(id)payload {
    if ([event isEqualToString:@"preview"] || [event isEqualToString:@"preview_error"]) {
        _previewPending = NO;
        if (!self.window.attachedSheet) {
            if ([event isEqualToString:@"preview"]) [self showPreview:payload];
            else [self showError:Text(payload)];
        }
        return;
    }
    if ([event isEqualToString:@"history"]) {
        self.jobs = payload;
        return;
    }
    if ([event isEqualToString:@"history_error"]) {
        [self showError:Text(payload)];
        return;
    }
    if (!self.busy) return;
    if ([event isEqualToString:@"finishing"]) {
        _cancelling = NO;
        _saving = YES;
        _status.stringValue = @"Saving subtitles…";
        [self refresh];
    } else if ([event isEqualToString:@"progress"]) {
        NSString *phase = Text(payload[@"phase"]);
        if ([phase isEqualToString:@"saving"]) {
            _cancelling = NO;
            _saving = YES;
            [self refresh];
        }
        if (_cancelling || [phase isEqualToString:@"done"]) return;
        NSNumber *percent = [payload[@"percent"] isKindOfClass:NSNumber.class] ? payload[@"percent"] : nil;
        NSDictionary *phases = @{
            @"download": @"Downloading speech model…",
            @"model-prepare": @"Preparing the speech model for this Mac…",
            @"prepare": @"Preparing audio…",
            @"transcribe": @"Transcribing speech…",
            @"split": @"Building subtitles…",
            @"saving": @"Saving subtitles…",
        };
        _status.stringValue = phases[phase] ?: Text(payload[@"message"]);
        if (_progress.indeterminate != (percent == nil)) {
            _progress.indeterminate = percent == nil;
            if (_progress.indeterminate) [_progress startAnimation:nil];
        }
        if (percent) _progress.doubleValue = percent.doubleValue;
    } else if ([event isEqualToString:@"complete"] || [event isEqualToString:@"error"] ||
               [event isEqualToString:@"cancelled"]) {
        BOOL complete = [event isEqualToString:@"complete"];
        BOOL cancelled = [event isEqualToString:@"cancelled"];
        NSString *path = complete ? Text(payload[@"output_path"]) : @"";
        self.result = path.length ? [NSURL fileURLWithPath:path] : nil;
        _resultJobID = self.result ? payload[@"id"] : nil;
        _status.textColor = complete || cancelled ? NSColor.secondaryLabelColor : NSColor.systemRedColor;
        _status.stringValue = complete
            ? @"Drag the SRT into CapCut, or use Captions → Add Captions."
            : (cancelled ? @"Cancelled. Create subtitles again whenever you’re ready." : Text(payload));
        self.busy = NO;
        _cancelling = NO;
        _saving = NO;
        [_progress stopAnimation:nil];
        [self refresh];
        Request("history", @{});
    }
}
@end

static SaptacController *controller;

void saptac_native_show(void) {
    if (!controller) controller = [SaptacController new];
    [controller showWindow:nil];
    [controller.window makeKeyAndOrderFront:nil];
}

void saptac_native_receive(const char *event, const char *json) {
    @autoreleasepool {
        NSString *name = [NSString stringWithUTF8String:event];
        NSData *data = [[NSString stringWithUTF8String:json] dataUsingEncoding:NSUTF8StringEncoding];
        if (!name || !data) return;
        dispatch_async(dispatch_get_main_queue(), ^{
            id payload = [NSJSONSerialization JSONObjectWithData:data
                options:NSJSONReadingFragmentsAllowed error:nil];
            if (payload) [controller receive:name payload:payload];
        });
    }
}
