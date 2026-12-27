; Marbles: light and shade. With shadows on, everything that isn't in front is
; dark, and two of the colours a sprite can have aren't colours at all: one
; brightens what's behind it, and the other darkens it.
;
; The floor's one flat drawing, made to move by where each of its lines is
; put. Left and right drift, up and down go quicker or slower, and B puts the
; lamp out or lights it again.

NAME    macro
        dc.b    'MARBLES'
        endm

        include "lib/start.i"

RED     equ     TILES
BLUE    equ     RED+16
SHADOW  equ     BLUE+16
BEAM    equ     SHADOW+8
LENS    equ     BEAM+16
CLOUDS  equ     LENS+16
FLOOR   equ     CLOUDS+128      ; 64 tiles across, 13 down
HORIZON equ     120
DEEP    equ     224-HORIZON     ; lines of floor: 104
HOW     equ     6               ; marbles

        rsset   Mine
Sideways rs.w   1               ; where we are, and how far along, in 256ths of a square
Along   rs.w    1
Speed   rs.w    1
Drift   rs.w    1
Lamp    rs.w    1               ; whether it's lit
Work    rs.b    256             ; one line of floor
SkyAt   rs.l    1

at      macro
        move.l  #$40000000+((((\1)+(\2)*WIDE+(\3)*2)&$3FFF)<<16)+((\1)>>14),a0
        endm

Main:   VRAM    TILES*32
        lea     RedMarble,a0
        move.l  #CloudsEnd-RedMarble,d0
        bsr     Copy
        CRAM    0
        lea     Palette,a0
        move.l  #128,d0
        bsr     Copy
        bsr     DrawFloor

        ; Clouds on plane A, twice across; the floor on plane B.
        at      PLANE_A,7,0
        move.w  #$2000+CLOUDS,d2
        moveq   #32,d0
        moveq   #4,d1
        bsr     Lay
        at      PLANE_A,7,32
        move.w  #$2000+CLOUDS,d2
        moveq   #32,d0
        moveq   #4,d1
        bsr     Lay
        at      PLANE_B,15,0
        move.w  #$4000+FLOOR,d2
        moveq   #64,d0
        moveq   #DEEP/8,d1
        bsr     Lay
        at      PLANE_A,2,16
        move.l  a0,VDP_CTRL
        lea     Title,a0
        move.w  #$8000,d1       ; (Letters in front: so what's behind them's bright as well.)
        bsr     Print

        move.w  #$8C89,VDP_CTRL ; shadows on, and 320 across
        move.w  #$8A07,VDP_CTRL ; a line interrupt every eight
        move.w  #$8014,VDP_CTRL
        move.w  #40,Speed
        move.w  #1,Lamp
        bsr     Frames
        bsr     Begin
.loop:  bsr     Frames
        bsr     Wait
        bra.s   .loop

Frames: move.b  Pad,d0
        move.w  Drift,d1
        btst    #PAD_LEFT,d0
        beq.s   .right
        subq.w  #1,d1
.right: btst    #PAD_RIGHT,d0
        beq.s   .up
        addq.w  #1,d1
.up:    cmp.w   #24,d1
        ble.s   .most
        moveq   #24,d1
.most:  cmp.w   #-24,d1
        bge.s   .least
        moveq   #-24,d1
.least: move.w  d1,Drift
        btst    #PAD_UP,d0
        beq.s   .slow
        cmp.w   #120,Speed
        bge.s   .slow
        addq.w  #2,Speed
.slow:  btst    #PAD_DOWN,d0
        beq.s   .lamp
        tst.w   Speed
        beq.s   .lamp
        subq.w  #2,Speed
.lamp:  btst    #PAD_B,Pressed
        beq.s   .go
        eor.w   #1,Lamp
        moveq   #3,d0
        bsr     Effect
.go:    move.w  Speed,d0
        add.w   d0,Along
        move.w  Frame+2,d0      ; it sways a little by itself
        and.w   #$1FE,d0
        lea     Sway,a0
        move.w  (a0,d0.w),d0
        add.w   Drift,d0
        add.w   d0,Sideways
        bsr     Floor
        bra     Marbles

; Every line of the floor, moved. A square's `wide` dots across on it, so half
; a turn's a square; and being a square further along is the same as being one to the side.
Floor:  lea     Across,a0
        move.l  Frame,d0
        lsr.l   #1,d0
        neg.w   d0
        swap    d0
        clr.w   d0
        move.w  #HORIZON-1,d1
        moveq   #0,d2
.sky:   cmp.w   #56,d2          ; the words stay put
        bge.s   .cloud
        clr.l   (a0)+
        bra.s   .next
.cloud: move.l  d0,(a0)+
.next:  addq.w  #1,d2
        dbf     d1,.sky
        lea     Lines(pc),a1
        move.w  Sideways,d3
        move.w  Along,d4
        moveq   #DEEP-1,d1
.line:  move.w  (a1)+,d5        ; how wide a square is here
        move.w  (a1)+,d0        ; and how far away, in 256ths
        add.w   d4,d0
        move.w  d3,d6
        btst    #8,d0
        beq.s   .even
        add.w   #256,d6
.even:  and.w   #511,d6         ; two squares, and it's where it was
        mulu    d5,d6
        lsr.l   #8,d6
        neg.w   d6
        ext.l   d6
        and.l   #$FFFF,d6
        move.l  d6,(a0)+
        dbf     d1,.line
        rts

; How wide the squares are on each line, and how far away: worked out as it's assembled.
Lines:
line    set     0
        rept    DEEP
        dc.w    6+line*58/DEEP,(256*64*8/(6+line*58/DEEP))&511
line    set     line+1
        endr

; Draws the floor: squares either side of the middle, on 104 lines 512 dots across.
DrawFloor:
        VRAM    FLOOR*32
        lea     Lines(pc),a3
        moveq   #0,d7           ; the line
        ; A tile's lines are together in memory, so each line goes in every 32nd byte.
.line:  move.w  (a3),d5
        addq.w  #4,a3
        lea     Work,a1
        move.w  d7,d4           ; further away's darker: colours 1 and 2, up to 7 and 8
        lsr.w   #5,d4
        add.w   d4,d4
        addq.w  #1,d4
        move.w  #-160,d0        ; dots from the middle
        move.w  #511,d6
        move.w  d5,d2
        add.w   d2,d2           ; a pair of squares
        move.w  #160,d1         ; begin in the right place in one
        ext.l   d1
        divu    d2,d1
        swap    d1
        neg.w   d1
        add.w   d2,d1
        moveq   #0,d3
.dot:   cmp.w   d2,d1
        blt.s   .in
        sub.w   d2,d1
.in:    moveq   #0,d0
        move.w  d4,d0
        cmp.w   d5,d1
        blt.s   .put
        addq.w  #1,d0
.put:   lsl.b   #4,d3
        or.b    d0,d3
        btst    #0,d6
        bne.s   .odd
        move.b  d3,(a1)+
.odd:   addq.w  #1,d1
        dbf     d6,.dot
        ; To where it goes: row, and line in the tile.
        move.w  d7,d0
        lsr.w   #3,d0
        mulu    #64*32,d0
        move.w  d7,d1
        and.w   #7,d1
        lsl.w   #2,d1
        add.w   d1,d0
        add.l   #FLOOR*32,d0
        move.w  #$8F20,VDP_CTRL ; 32 on, each time
        lea     Work,a1
        moveq   #1,d6           ; the left half of every long, and then the right
.half:  move.l  d0,d1
        and.l   #$3FFF,d1
        swap    d1
        or.l    #$40000000,d1
        move.l  d0,d2
        lsr.l   #7,d2
        lsr.l   #7,d2
        or.w    d2,d1
        move.l  d1,VDP_CTRL
        move.l  a1,a2
        moveq   #63,d2
.word:  move.w  (a2)+,VDP_DATA
        addq.l  #2,a2
        dbf     d2,.word
        addq.l  #2,d0
        addq.l  #2,a1
        dbf     d6,.half
        move.w  #$8F02,VDP_CTRL
        addq.w  #1,d7
        cmp.w   #DEEP,d7
        bne     .line
        rts

; The marbles, each with a shadow; and then the light. What's first in the
; list is what shows: so the light's behind the marbles, and the shadows are dark in it.
Marbles:
        lea     Sprites,a0
        lea     Bounce,a2
        lea     Swing2,a1
        moveq   #1,d5           ; the next sprite
        move.l  Frame,d7
        moveq   #0,d6
.each:  move.w  d6,d0           ; where each is, by its own time
        mulu    #43,d0
        add.w   d7,d0
        and.w   #$FF,d0
        add.w   d0,d0
        move.w  (a1,d0.w),d1    ; across
        move.w  d6,d2
        mulu    #14,d2
        move.w  #128+182,d3
        sub.w   d2,d3           ; the floor under it
        move.w  d6,d0
        mulu    #37,d0
        add.w   d7,d0
        add.w   d7,d0
        and.w   #$7F,d0
        add.w   d0,d0
        move.w  (a2,d0.w),d4    ; how high
        move.w  d3,d0
        sub.w   d4,d0
        sub.w   #24,d0
        move.w  d0,(a0)+
        move.w  #$0F00,d2
        bsr.s   Next
        move.w  #$8000+RED,d2
        btst    #0,d6
        beq.s   .red
        move.w  #$8000+BLUE,d2
.red:   move.w  d2,(a0)+
        move.w  d1,(a0)+
        ; Its shadow's further off the higher it is.
        move.w  d3,(a0)+
        move.w  #$0D00,d2
        bsr.s   Next
        move.w  #$E000+SHADOW,(a0)+
        lsr.w   #2,d4
        add.w   d4,d1
        move.w  d1,(a0)+
        addq.w  #1,d6
        cmp.w   #HOW,d6
        bne.s   .each

        ; The lamp's light goes from side to side: sixteen sprites, the corners rounded off.
        tst.w   Lamp
        beq.s   .dark
        move.w  d7,d0
        add.w   d0,d0
        and.w   #$1FE,d0
        lea     Swing,a1
        move.w  (a1,d0.w),d4    ; the middle of it
        move.w  #128+72,d3
        lea     Light(pc),a1
        moveq   #3,d1
.beam:  moveq   #3,d6
        move.w  d4,d0
        sub.w   #64,d0
.piece: move.w  d3,(a0)+
        move.w  #$0F00,d2
        bsr.s   Next
        move.w  (a1)+,(a0)+
        move.w  d0,(a0)+
        add.w   #32,d0
        dbf     d6,.piece
        add.w   #32,d3
        dbf     d1,.beam
.dark:  clr.b   -5(a0)          ; the last has none after it
        rts
; A sprite's size, d2, and which comes after it.
Next:   or.w    d5,d2
        move.w  d2,(a0)+
        addq.w  #1,d5
        rts

; (A corner's one drawing, turned over.)
B       equ     $E000+BEAM
L       equ     $E000+LENS
Light:  dc.w    L+$1800,B,B,L+$1000
        dc.w    B,B,B,B
        dc.w    B,B,B,B
        dc.w    L+$0800,B,B,L

Blank:  move.l  #Sky+2,SkyAt
        CRAM    0
        move.w  Sky,VDP_DATA
        rts
Line:   move.l  SkyAt,a0
        cmp.l   #SkyEnd,a0
        beq.s   .done
        CRAM    0
        move.w  (a0)+,VDP_DATA
        move.l  a0,SkyAt
.done:  rts

Title:  dc.b    'MARBLES',0
        even
Swing:  sine.w  256,110,128+160
Swing2: sine.w  256,136,128+144
Sway:   sine.w  256,14
Bounce:
        dc.w    0,3,6,9,12,15,18,20,23,26,28,31,33,35,38,40,42,44,46,48,50,51,53,55,56,57,59,60,61,62,63,64
        dc.w    65,65,66,66,67,67,67,68,68,68,67,67,67,66,66,65,65,64,63,62,61,60,59,57,56,55,53,51,50,48,46,44
        dc.w    42,40,38,35,33,31,28,26,23,20,18,15,12,9,6,3,0,2,4,6,8,9,11,12,13,15,16,17,18,19,19,20
        dc.w    20,21,21,21,21,21,21,20,20,19,19,18,17,16,15,13,12,11,9,8,6,4,2,0,1,2,3,3,3,3,2,1

Sky:    rgb     $2448DA,$246DDA,$246DDA,$486DFF,$4891FF,$4891FF,$6D91FF,$6DB6FF,$6DB6FF,$91B6FF,$91DAFF,$B6DAFF,$B6DAFF,$DADAFF,$DAFFFF,$000024
SkyEnd:

Palette:
        rgb     0,$FFFFFF,$DADAFF,$FF9191,$FF4848,$DA2424,$910000,$480000,$FFFFFF,$91B6FF,$4891FF,$246DDA,$2448B6,$000048,0,0
        rgb     0,$FFFFFF,$DADAFF,$91B6FF,0,0,0,0,0,0,0,0,0,0,0,0
        rgb     0,$B66D6D,$486DB6,$DA6D6D,$486DDA,$FF6D6D,$4891FF,$FF4848,$2448FF,0,0,0,0,0,0,0
        rgb     0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0

        include "lib/marbles.i"

Song:   z80     $C00
        include "lib/glass.z"
        endz80
SongEnd:
