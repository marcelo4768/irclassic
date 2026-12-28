// IRClassic Web — complementos: emojis por categorías, subida de archivos a
// terceros (FormData), traducción por IA (endpoint OpenAI-compatible) y
// notificaciones web opcionales.

import { aiReady } from './state.js';

// ---------------------------------------------------------------------------
// Emojis
// ---------------------------------------------------------------------------

const RAW_EMOJIS = {
  smileys: `😀|cara sonriente|grin happy smile
😃|cara alegre|happy joy
😄|cara feliz|smile happy
😁|cara radiante|grin
😆|cara riendo|laugh
😅|cara con sudor|sweat smile
😂|cara llorando de risa|joy laugh
🤣|cara revolcándose de risa|rofl
😊|cara sonrojada|blush
😇|cara con aureola|angel
🙂|cara leve sonrisa|slight smile
🙃|cara al revés|upside down
😉|cara guiñando|wink
😌|cara aliviada|relieved
😍|ojos de corazón|heart eyes love
🥰|cara enamorada|smiling hearts love
😘|beso|kiss
😗|cara besando|kissing
😙|beso sonriente|kiss smile
😚|beso sonrojado|kiss blush
😋|cara saboreando|yum
😛|cara con lengua|tongue
😝|lengua apretada|tongue squint
😜|guiño con lengua|wink tongue
🤪|cara loca|zany
🤨|ceja levantada|raised eyebrow
🧐|monóculo|monocle
🤓|cara nerd|nerd
😎|gafas de sol|cool
🤩|ojos de estrella|star struck
🥳|cara festejando|party
😏|cara pícara|smirk
😒|cara inconforme|unamused
😞|decepcionado|disappointed
😔|pensativo|pensive
😟|preocupado|worried
😕|confundido|confused
🙁|cara triste|slight frown
☹️|cara muy triste|frown
😣|perseverante|persevere
😖|confundido|confounded
😫|cansado|tired
😩|agotado|weary
🥺|ojitos suplicantes|pleading puppy
😢|cara llorando|cry
😭|llorando fuerte|sob
😤|resoplando|triumph huff
😠|enfadado|angry
😡|furioso|rage
🤯|cabeza explotando|mind blown
😳|sonrojado|flushed
🥵|calor|hot
🥶|frío|cold
😱|gritando de miedo|scream
😨|asustado|fearful
😰|ansioso|anxious sweat
😥|triste aliviado|disappointed relieved
😓|sudor frío|downcast sweat
🤗|abrazo|hug
🤔|pensando|thinking
🤭|risita tapada|hand over mouth
🤫|silencio|shush
🤥|mentiroso|liar
😶|sin boca|no mouth
😐|neutral|neutral
😑|inexpresivo|expressionless
😬|mueca|grimace
🙄|ojos en blanco|roll eyes
😯|sorprendido|hushed
😦|boquiabierto|frowning open mouth
😧|angustiado|anguished
😮|boca abierta|open mouth
😲|asombrado|astonished
🥱|bostezando|yawn
😴|durmiendo|sleep
🤤|babeando|drool
😪|somnoliento|sleepy
😵|mareado|dizzy
🤐|boca cerrada|zipper mouth
🥴|aturdido|woozy
🤢|náuseas|nauseated
🤮|vomitando|vomit
🤧|estornudando|sneeze
😷|mascarilla|mask
🤒|fiebre|thermometer
🤕|venda|bandage
`,
  people: `👋|saludo|wave hello
🤚|mano levantada|raised back hand
🖐️|mano abierta|hand
✋|alto|stop hand
🖖|saludo vulcano|vulcan
👌|ok|ok hand
🤌|gesto italiano|pinched fingers
🤏|pizca|pinch
✌️|victoria|peace
🤞|dedos cruzados|crossed fingers
🤟|te quiero|love you
🤘|cuernos|rock
🤙|llámame|call me
👈|señalar izquierda|point left
👉|señalar derecha|point right
👆|señalar arriba|point up
👇|señalar abajo|point down
☝️|índice arriba|index up
👍|pulgar arriba|thumbs up like
👎|pulgar abajo|thumbs down
✊|puño|fist
👊|puñetazo|punch
🤛|puño izquierdo|left fist
🤜|puño derecho|right fist
👏|aplausos|clap
🙌|manos arriba|raise hands
👐|manos abiertas|open hands
🤲|palmas juntas|palms up
🤝|apretón de manos|handshake
🙏|por favor gracias|pray thanks
✍️|escribiendo|writing
💅|uñas|nail polish
🤳|selfi|selfie
💪|fuerza|muscle
🦾|brazo mecánico|mechanical arm
🦿|pierna mecánica|mechanical leg
🦵|pierna|leg
🦶|pie|foot
👂|oído|ear
🦻|oído con audífono|ear hearing aid
👃|nariz|nose
🧠|cerebro|brain
🫀|corazón|heart organ
🫁|pulmones|lungs
🦷|diente|tooth
🦴|hueso|bone
👀|ojos|eyes
👁️|ojo|eye
👅|lengua|tongue
👄|labios|lips
💋|beso|kiss mark
👶|bebé|baby
👧|niña|girl
🧒|niño|child
👦|chico|boy
👩|mujer|woman
🧑|persona|person
👨|hombre|man
👵|anciana|old woman
🧓|persona mayor|older adult
👴|anciano|old man
👳|turbante|turban
🧕|pañuelo|headscarf
🧔|barba|beard
👰|novia|bride
🤵|novio|groom
👸|princesa|princess
🤴|príncipe|prince
🦸|superhéroe|superhero
🦹|supervillano|supervillain
🧙|mago|mage
🧚|hada|fairy
🧛|vampiro|vampire
🧜|sirena|merperson
🧝|elfo|elf
🧞|genio|genie
🧟|zombi|zombie
💆|masaje|massage
💇|corte de pelo|haircut
🚶|caminando|walking
🧍|de pie|standing
🧎|arrodillado|kneeling
🏃|corriendo|running
💃|bailarina|dancer
🕺|bailarín|dancer man
👯|conejitas|people bunny ears
🧖|sauna|sauna
🧗|escalando|climbing
🤺|esgrima|fencing
🏇|carrera de caballos|horse racing
⛷️|esquí|ski
🏂|snowboard|snowboard
🏌️|golf|golf
🏄|surf|surfing
🚣|remo|rowing
🏊|natación|swimming
⛹️|baloncesto|basketball
🏋️|pesas|weightlifting
🚴|ciclismo|cycling
🚵|mountain bike|mountain biking
🤸|voltereta|cartwheel
🤼|lucha|wrestling
🤽|waterpolo|water polo
🤾|balonmano|handball
🤹|malabares|juggling
🧘|meditación|meditation
👭|dos mujeres|women holding hands
👫|pareja|couple
👬|dos hombres|men holding hands
💏|beso pareja|kiss couple
💑|pareja corazón|couple with heart
👪|familia|family
`,
  animals: `🐶|perro|dog
🐱|gato|cat
🐭|ratón|mouse
🐹|hámster|hamster
🐰|conejo|rabbit
🦊|zorro|fox
🐻|oso|bear
🐼|oso panda|panda
🐨|koala|koala
🐯|tigre|tiger
🦁|león|lion
🐮|vaca|cow
🐷|cerdo|pig
🐸|rana|frog
🐵|mono|monkey face
🙈|mono no ve|see no evil
🙉|mono no oye|hear no evil
🙊|mono no habla|speak no evil
🐒|mono|monkey
🐔|gallina|chicken
🐧|pingüino|penguin
🐦|pájaro|bird
🐤|pollito|baby chick
🐣|pollito saliendo|hatching chick
🐥|pollito|hatched chick
🦆|pato|duck
🦅|águila|eagle
🦉|búho|owl
🦇|murciélago|bat
🐺|lobo|wolf
🐗|jabalí|boar
🐴|caballo|caballo horse face
🦄|unicornio|unicorn
🐝|abeja|bee
🐛|oruga|bug
🦋|mariposa|butterfly
🐌|caracol|snail
🐞|mariquita|ladybug
🐜|hormiga|ant
🦟|mosquito|mosquito
🦗|grillo|cricket
🕷️|araña|spider
🕸️|telaraña|spider web
🦂|escorpión|scorpion
🐢|tortuga|turtle
🐍|serpiente|snake
🦎|lagarto|lizard
🦖|tiranosaurio|dinosaur
🦕|dinosaurio|sauropod
🐙|pulpo|octopus
🦑|calamar|squid
🦐|gamba|shrimp
🦞|langosta|lobster
🦀|cangrejo|crab
🐡|pez globo|blowfish
🐠|pez tropical|tropical fish
🐟|pez|fish
🐬|delfín|dolphin
🐳|ballena|whale
🐋|ballena|whale
🦈|tiburón|shark
🐊|cocodrilo|crocodile
🐅|tigre|tiger
🐆|leopardo|leopard
🦓|cebra|zebra
🦍|gorila|gorilla
🦧|orangután|orangutan
🐘|elefante|elephant
🦛|hipopótamo|hippo
🦏|rinoceronte|rhino
🐪|camello|camel
🐫|dromedario|two hump camel
🦒|jirafa|giraffe
🦘|canguro|kangaroo
🐃|búfalo|water buffalo
🐂|buey|ox
🐄|vaca|cow
🐎|caballo|horse
🐖|cerdo|pig
🐏|carnero|ram
🐑|oveja|sheep
🐐|cabra|goat
🦌|ciervo|deer
🐕|perro|dog
🐩|caniche|poodle
🦮|perro guía|guide dog
🐈|gato|cat
🐓|gallo|rooster
🦃|pavo|turkey
🦚|pavo real|peacock
🦜|loro|parrot
🦢|cisne|swan
🦩|flamenco|flamingo
🕊️|paloma|dove
🐇|conejo|rabbit
🦝|mapache|raccoon
🦨|mofeta|skunk
🦡|tejón|badger
🦦|nutria|otter
🦥|perezoso|sloth
🐁|ratón|mouse
🐀|rata|rat
🐿️|ardilla|chipmunk
🦔|erizo|hedgehog
`,
  food: `🍏|manzana verde|green apple
🍎|manzana roja|red apple
🍐|pera|pear
🍊|mandarina|orange
🍋|limón|lemon
🍌|plátano|banana
🍉|sandía|watermelon
🍇|uvas|grapes
🍓|fresa|strawberry
🫐|arándanos|blueberries
🍈|melón|melon
🍒|cerezas|cherries
🍑|melocotón|peach
🥭|mango|mango
🍍|piña|pineapple
🥥|coco|coconut
🥝|kiwi|kiwi
🍅|tomate|tomato
🍆|berenjena|eggplant
🥑|aguacate|avocado
🥦|brócoli|broccoli
🥬|hoja verde|leafy green
🥒|pepino|cucumber
🌶️|chile|hot pepper
🫑|pimiento|bell pepper
🌽|maíz|corn
🥕|zanahoria|carrot
🫒|aceituna|olive
🧄|ajo|garlic
🧅|cebolla|onion
🥔|patata|potato
🍠|batata|sweet potato
🥐|cruasán|croissant
🥯|bagel|bagel
🍞|pan|bread
🥖|baguette|baguette
🥨|pretzel|pretzel
🧇|gofre|waffle
🥞|tortitas|pancakes
🧀|queso|cheese
🍖|carne|meat on bone
🍗|muslo de pollo|poultry leg
🥩|filete|steak
🥓|bacon|bacon
🍔|hamburguesa|hamburger
🍟|patatas fritas|fries
🍕|pizza|pizza
🌭|perrito caliente|hot dog
🥪|sándwich|sandwich
🌮|taco|taco
🌯|burrito|burrito
🥙|kebab|stuffed flatbread
🧆|falafel|falafel
🥘|paella|paella
🍲|estofado|stew
🥣|cuenco|c bowl
🥗|ensalada|salad
🍿|palomitas|popcorn
🧈|mantequilla|butter
🧂|sal|salt
🥫|conserva|canned food
🍱|bento|bento
🍘|galleta de arroz|rice cracker
🍙|onigiri|rice ball
🍚|arroz|rice
🍛|curry|curry rice
🍜|ramen|ramen
🍝|espaguetis|spaghetti
🍢|brocheta|oden
🍣|sushi|sushi
🍤|gamba frita|fried shrimp
🍥|narutomaki|fish cake
🥮|pastel de luna|moon cake
🍡|dango|dango
🥟|empanadilla|dumpling
🥠|galleta de fortuna|fortune cookie
🥡|caja para llevar|takeout box
🍦|helado|ice cream
🍧|granizado|shaved ice
🍨|helado|ice cream bowl
🍩|dónut|donut
🍪|galleta|cookie
🎂|tarta|birthday cake
🍰|pastel|cake
🧁|cupcake|cupcake
🥧|tarta|pie
🍫|chocolate|chocolate
🍬|caramelo|candy
🍭|piruleta|lollipop
🍮|flan|custard
🍯|miel|honey
🍼|biberón|baby bottle
🥛|leche|milk
☕|café|coffee
🫖|tetera|teapot
🍵|té|tea
🍶|sake|sake
🍾|champán|champagne
🍷|vino|wine
🍸|cóctel|cocktail
🍹|bebida tropical|tropical drink
🍺|cerveza|beer
🍻|jarras de cerveza|beers
🥂|brindis|clinking glasses
🥃|whisky|tumbler
🥤|refresco|cup with straw
🧋|bubble tea|bubble tea
`,
  travel: `🚗|coche|coche car
🚕|taxi|taxi
🚙|todoterreno|suv
🚌|autobús|bus
🚎|trolebús|trolleybus
🏎️|coche de carreras|race car
🚓|coche de policía|police car
🚑|ambulancia|ambulance
🚒|camión de bomberos|fire engine
🚐|furgoneta|minibus
🚚|camión|camion truck
🚛|cabeza tractora|articulated lorry
🚜|tractor|tractor
🛴|patinete|kick scooter
🚲|bicicleta|bicycle
🛵|scooter|motor scooter
🏍️|motocicleta|motorcycle
🛺|rickshaw|auto rickshaw
🚨|sirena|police light
🚔|coche policía|oncoming police car
🚍|autobús|oncoming bus
🚘|coche|oncoming automobile
🚖|taxi|oncoming taxi
🚡|teleférico|aerial tramway
🚠|telesilla|mountain cableway
🚟|ferrocarril suspendido|suspension railway
🚃|vagón|railway car
🚋|tranvía|tram car
🚞|tren de montaña|mountain railway
🚝|monorraíl|monorail
🚄|tren rápido|bullettrain
🚅|tren bala|bullettrain front
🚈|tren ligero|light rail
🚂|locomotora|steam locomotive
🚆|tren|train
🚇|metro|metro
🚊|tranvía|tram
🚉|estación|station
✈️|avión|airplane
🛫|despegue|airplane departure
🛬|aterrizaje|airplane arrival
🛩️|avión pequeño|small airplane
🛰️|satélite|satellite
🚀|cohete|rocket
🛸|ovni|flying saucer
🚁|helicóptero|helicopter
🛶|canoa|canoe
⛵|velero|sailboat
🚤|lancha|speedboat
🛥️|yate|motor boat
🛳️|crucero|passenger ship
⛴️|transbordador|ferry
🚢|barco|ship
⚓|ancla|anchor
⛽|gasolinera|fuel pump
🚧|obras|construction
🚦|semáforo|vertical traffic light
🚥|semáforo horizontal|horizontal traffic light
🚏|parada de autobús|bus stop
🗺️|mapa|world map
🗿|moái|moai
🗽|estatua de la libertad|statue of liberty
🗼|torre de Tokio|tokyo tower
🏰|castillo europeo|european castle
🏯|castillo japonés|japanese castle
🏟️|estadio|stadium
🎡|noria|ferris wheel
🎢|montaña rusa|roller coaster
🎠|carrusel|carousel horse
⛲|fuente|fountain
⛱️|sombrilla|umbrella on ground
🏖️|playa|beach
🏝️|isla desierta|desert island
🏜️|desierto|desert
🌋|volcán|volcano
⛰️|montaña|mountain
🏔️|montaña nevada|snow capped mountain
🗻|monte Fuji|mount fuji
🏕️|camping|camping
⛺|tienda de campaña|tent
🏠|casa|house
🏡|casa con jardín|house with garden
🏘️|casas|houses
🏚️|casa abandonada|derelict house
🏗️|construcción|building construction
🏭|fábrica|factory
🏢|edificio|office building
🏬|centro comercial|department store
🏣|oficina de correos|post office
🏥|hospital|hospital
🏦|banco|bank
🏨|hotel|hotel
🏪|tienda 24h|convenience store
🏫|escuela|school
🏩|hotel del amor|love hotel
💒|boda|wedding
🏛️|edificio clásico|classical building
⛪|iglesia|church
🕌|mezquita|mosque
🕍|sinagoga|synagogue
🛕|templo hindú|hindu temple
🕋|Kaaba|kaaba
⛩️|torii|shinto shrine
🛤️|vía de tren|railway track
🛣️|autopista|motorway
🗾|mapa de Japón|map of japan
🎑|ceremonia de la luna|moon viewing
🏞️|parque nacional|national park
🌅|amanecer|sunrise
🌄|amanecer sobre montañas|sunrise over mountains
🌠|estrella fugaz|shooting star
🎇|bengala|sparkler
🎆|fuegos artificiales|fireworks
🌇|atardecer|city sunset
🌆|ciudad al atardecer|cityscape dusk
🏙️|ciudad|cityscape
🌃|noche estrellada|night with stars
🌌|vía láctea|milky way
🌉|puente de noche|bridge at night
🌁|niebla|foggy
`,
  activities: `⚽|fútbol|soccer
🏀|baloncesto|basketball
🏈|fútbol americano|football
⚾|béisbol|baseball
🥎|sóftbol|softball
🎾|tenis|tennis
🏐|voleibol|volleyball
🏉|rugby|rugby
🥏|frisbi|flying disc
🎱|billar|pool 8 ball
🏓|ping pong|ping pong
🏸|bádminton|badminton
🏒|hockey hielo|ice hockey
🏑|hockey hierba|field hockey
🥍|lacrosse|lacrosse
🏏|críquet|cricket
🥊|boxeo|boxing glove
🥋|artes marciales|martial arts
🎽|camiseta running|running shirt
🛹|monopatín|skateboard
🛼|patín|roller skate
🛷|trineo|sled
⛸️|patinaje hielo|ice skate
🎿|esquí|skis
🏂|snowboard|snowboard
🤿|buceo|diving mask
🎪|circo|circus tent
🎭|artes escénicas|performing arts
🎨|paleta|artist palette
🎬|claqueta|clapper board
🎤|micrófono|microphone
🎧|auriculares|headphone
🎼|partitura|musical score
🎹|piano|piano
🥁|tambor|drum
🎷|saxofón|saxophone
🎺|trompeta|trumpet
🎸|guitarra|guitar
🪕|banjo|banjo
🎻|violín|violin
🎲|dado|game die
♟️|peón de ajedrez|chess pawn
🎯|diana|direct hit
🎳|bolos|bowling
🎮|videojuego|video game
🎰|tragaperras|slot machine
🧩|puzzle|puzzle piece
🏆|trofeo|trophy
🥇|medalla oro|1st place
🥈|medalla plata|2nd place
🥉|medalla bronce|3rd place
🏅|medalla|sports medal
🎖️|condecoración|military medal
🎗️|lazo|reminder ribbon
🎟️|entradas|admission tickets
🎫|entrada|ticket
🎃|calabaza Halloween|jack o lantern
🎄|árbol de Navidad|christmas tree
🎆|fuegos artificiales|fireworks
🎇|bengala|sparkler
🧨|petardo|firecracker
✨|destellos|sparkles
🎈|globo|balloon
🎉|confeti|party popper
🎊|bola de confeti|confetti ball
🎋|árbol tanabata|tanabata tree
🎍|decoración de año nuevo|pine decoration
🎎|muñecas japonesas|japanese dolls
🎏|banderines de carpa|carp streamer
🎐|campanilla de viento|wind chime
🎑|ceremonia de la luna|moon viewing
🧿|nazar|nazar amulet
`,
  objects: `⌚|reloj|watch
📱|móvil|mobile phone
💻|portátil|laptop
⌨️|teclado|keyboard
🖥️|monitor|desktop computer
🖨️|impresora|printer
🖱️|ratón|mouse
🖲️|trackball|trackball
💽|minidisc|minidisc
💾|disquete|floppy disk
💿|CD|cd
📀|DVD|dvd
📼|vídeo VHS|videocassette
📷|cámara|camera
📸|cámara con flash|camera with flash
📹|videocámara|video camera
🎥|cámara de cine|movie camera
📽️|proyector|film projector
🎞️|fotogramas|film frames
📞|teléfono|telephone receiver
☎️|teléfono fijo|telephone
📟|buscapersonas|pager
📠|fax|fax machine
📺|televisión|television
📻|radio|radio
🎙️|micrófono estudio|studio microphone
🎚️|deslizador|level slider
🎛️|mandos|control knobs
🧭|brújula|compass
⏱️|cronómetro|stopwatch
⏲️|temporizador|timer clock
⏰|despertador|alarm clock
🕰️|reloj de chimenea|mantelpiece clock
⌛|reloj de arena|hourglass
⏳|reloj de arena corriendo|hourglass flowing
📡|antena satélite|satellite antenna
🔋|batería|battery
🔌|enchufe|electric plug
💡|bombilla|light bulb
🔦|linterna|flashlight
🕯️|vela|candle
🪔|lámpara diya|diya lamp
🧯|extintor|fire extinguisher
🛢️|barril|oil drum
💸|dinero volando|money with wings
💵|billete|dollar banknote
💰|bolsa de dinero|money bag
💳|tarjeta|credit card
💎|gema|gem stone
⚖️|balanza|balance scale
🧰|caja de herramientas|toolbox
🪛|destornillador|screwdriver
🔧|llave inglesa|wrench
🔨|martillo|hammer
⚒️|martillo y pico|hammer and pick
🛠️|herramientas|hammer and wrench
⛏️|pico|pick
🔩|tuerca|nut and bolt
⚙️|engranaje|gear
🧱|ladrillo|brick
⛓️|cadena|chains
🧲|imán|magnet
🔫|pistola de agua|water pistol
💣|bomba|bomb
🧨|petardo|firecracker
🪓|hacha|axe
🔪|cuchillo|kitchen knife
🗡️|daga|dagger
⚔️|espadas cruzadas|crossed swords
🛡️|escudo|shield
🚬|cigarrillo|cigarette
⚰️|ataúd|coffin
🪦|lápida|headstone
⚱️|urna|funeral urn
🏺|ánfora|amphora
🔮|bola de cristal|crystal ball
📿|rosario|prayer beads
🧿|nazar|nazar amulet
💈|barbería|barber pole
⚗️|alambique|alembic
🔭|telescopio|telescope
🔬|microscopio|microscope
🕳️|agujero|hole
🩹|tirita|adhesive bandage
🩺|estetoscopio|stethoscope
💊|píldora|pill
💉|jeringa|syringe
🧬|ADN|dna
🦠|microbio|microbe
🧫|placa de Petri|petri dish
🧪|tubo de ensayo|test tube
🌡️|termómetro|thermometer
🧹|escoba|broom
🧺|cesta|cesta basket
🧻|papel higiénico|roll of paper
🚽|inodoro|toilet
🚰|agua potable|potable water
🚿|ducha|shower
🛁|bañera|bathtub
🛀|bañándose|person taking bath
🧼|jabón|soap
🪒|navaja|razor
🧽|esponja|sponge
🧴|loción|lotion bottle
🛎️|timbre de hotel|bellhop bell
🔑|llave|key
🗝️|llave antigua|old key
🚪|puerta|door
🪑|silla|chair
🛋️|sofá|sofa lamp
🛏️|cama|bed
🛌|durmiendo|person in bed
🧸|oso de peluche|teddy bear
🖼️|cuadro|framed picture
🛍️|bolsas de compras|shopping bags
🛒|carrito|shopping cart
🎁|regalo|wrapped gift
🎈|globo|balloon
🎀|lazo|ribbon
🪄|varita mágica|magic wand
🎊|confeti|confetti ball
🎉|fiesta|party popper
🏮|farol rojo|red paper lantern
🎐|campanilla|wind chime
✉️|sobre|envelope
📩|sobre con flecha|envelope with arrow
📨|sobre entrante|incoming envelope
📧|correo|e-mail
💌|carta de amor|love letter
📥|bandeja entrada|inbox tray
📤|bandeja salida|outbox tray
📦|paquete|package
🏷️|etiqueta|label
📪|buzón cerrado|mailbox closed
📫|buzón abierto|mailbox
📬|buzón con correo|mailbox with mail
📭|buzón vacío|mailbox empty
📮|buzón de correos|postbox
📜|pergamino|scroll
📃|página|page with curl
📄|documento|page facing up
📑|marcadores|bookmark tabs
🧾|recibo|receipt
📊|gráfico barras|bar chart
📈|gráfico subida|chart increasing
📉|gráfico bajada|chart decreasing
🗒️|bloc de notas|spiral notepad
🗓️|calendario|spiral calendar
📆|calendario|tear-off calendar
📅|calendario|calendar
🗑️|papelera|wastebasket
📇|fichero|card index
🗳️|urna electoral|ballot box
🗄️|archivador|file cabinet
📋|portapapeles|clipboard
📁|carpeta|file folder
📂|carpeta abierta|open file folder
🗂️|separadores|card index dividers
📰|periódico|newspaper
📓|cuaderno|notebook
📔|cuaderno decorado|notebook with decorative cover
📒|cuaderno|ledger
📕|libro cerrado|closed book
📗|libro verde|green book
📘|libro azul|blue book
📙|libro naranja|orange book
📚|libros|books
📖|libro abierto|open book
🔖|marcapáginas|bookmark
🔗|enlace|link
📎|clip|paperclip
🖇️|clips|linked paperclips
📐|escuadra|triangular ruler
📏|regla|straight ruler
📌|chincheta|pushpin
📍|marcador|round pushpin
✂️|tijeras|scissors
🖊️|bolígrafo|pen
🖋️|pluma|fountain pen
✒️|plumilla|black nib
🖌️|pincel|paintbrush
🖍️|crayón|crayon
📝|nota|memo
✏️|lápiz|pencil
🔍|lupa|lupa magnifying glass tilted left
🔎|lupa derecha|magnifying glass tilted right
🔏|candado con pluma|locked with pen
🔐|candado con llave|locked with key
🔒|candado|candado lock
🔓|candado abierto|unlocked
`,
  symbols: `🔥|fuego|fire flame hot
❤️|corazón rojo|red heart love
🧡|corazón naranja|orange heart
💛|corazón amarillo|yellow heart
💚|corazón verde|green heart
💙|corazón azul|blue heart
💜|corazón morado|purple heart
🖤|corazón negro|black heart
🤍|corazón blanco|white heart
🤎|corazón marrón|brown heart
💔|corazón roto|broken heart
❣️|corazón exclamación|heart exclamation
💕|dos corazones|two hearts
💞|corazones girando|revolving hearts
💓|corazón latiendo|beating heart
💗|corazón creciente|growing heart
💖|corazón brillante|sparkling heart
💘|corazón flecha|heart with arrow
💝|corazón regalo|heart with ribbon
💟|decoración corazón|heart decoration
☮️|paz|peace symbol
✝️|cruz latina|latin cross
☪️|estrella y media luna|star and crescent
🕉️|om|om symbol
☸️|rueda dharma|dharma wheel
✡️|estrella de David|star of david
🔯|estrella de seis puntas|six pointed star
🕎|menorá|menorah
☯️|yin yang|yin yang
☦️|cruz ortodoxa|orthodox cross
🛐|lugar de culto|place of worship
⛎|Ofiuco|ophiuchus
♈|Aries|aries
♉|Tauro|taurus
♊|Géminis|gemini
♋|Cáncer|cancer
♌|Leo|leo
♍|Virgo|virgo
♎|Libra|libra
♏|Escorpio|scorpio
♐|Sagitario|sagittarius
♑|Capricornio|capricorn
♒|Acuario|aquarius
♓|Piscis|pisces
🆔|ID|id button
⚛️|átomo|atom symbol
🉑|aceptable|acceptable
☢️|radiactivo|radioactive
☣️|bioterrorismo|biohazard
📴|móvil apagado|mobile phone off
📳|modo vibración|vibration mode
📵|móvil prohibido|no mobile phones
🚫|prohibido|no entry prohibited
🔇|silencio|muted speaker
🔈|altavoz bajo|speaker low volume
🔉|altavoz medio|speaker medium volume
🔊|altavoz alto|speaker high volume
🔕|sin sonido|bell with slash
📢|megáfono|megaphone
📣|mega megáfono|cheering megaphone
💠|rombo|diamond with a dot
🔘|botón|radio button
🔴|círculo rojo|red circle
🟠|círculo naranja|orange circle
🟡|círculo amarillo|yellow circle
🟢|círculo verde|green circle
🔵|círculo azul|blue circle
🟣|círculo morado|purple circle
⚫|círculo negro|black circle
⚪|círculo blanco|white circle
🟤|círculo marrón|brown circle
⭕|círculo hueco|hollow red circle
✅|botón check|check mark button
☑️|casilla marcada|check box with check
✔️|check|check mark
❌|cruz|cross mark
❎|botón cruz|cross mark button
➕|más|plus
➖|menos|minus
➗|dividir|divide
✖️|multiplicar|multiply
🟰|igual|heavy equals sign
♾️|infinito|infinity
‼️|doble exclamación|double exclamation
⁉️|exclamación interrogación|interrobang
❓|interrogación roja|red question mark
❔|interrogación blanca|white question mark
❕|exclamación blanca|white exclamation mark
❗|exclamación roja|red exclamation mark
〰️|onda|wavy dash
💱|cambio moneda|currency exchange
💲|dólar|dollar sign
💶|euro|euro banknote
💷|libra|pound banknote
💴|yen|yen banknote
💹|mercado al alza|chart increasing with yen
🔜|pronto|soon arrow
🔝|top|top arrow
🔙|atrás|back arrow
🔚|fin|end arrow
🔛|on|on arrow
🔄|flechas circulares|arrows counterclockwise
🔃|flechas sentido horario|arrows clockwise
🔁|repetir|repeat button
🔂|repetir uno|repeat single button
▶️|reproducir|play button
⏩|avanzar rápido|fast-forward
⏭️|siguiente|next track
⏯️|reproducir pausa|play or pause
◀️|retroceder|reverse button
⏪|rebobinar|fast reverse
⏮️|anterior|last track
🔼|arriba|upwards button
⏫|subir rápido|fast up
🔽|abajo|downwards button
⏬|bajar rápido|fast down
⏸️|pausa|pause button
⏹️|detener|stop button
⏺️|grabar|record button
⏏️|expulsar|eject button
🎦|cine|cinema
🔅|brillo bajo|dim button
🔆|brillo alto|bright button
📶|señal|antenna bars
🔱|tridente|trident emblem
⚜️|flor de lis|fleur-de-lis
🔰|principiante|japanese symbol for beginner
♻️|reciclar|recycling symbol
🎵|nota musical|musical note
🎶|notas musicales|musical notes
➡️|flecha derecha|right arrow
⬅️|flecha izquierda|left arrow
⬆️|flecha arriba|up arrow
⬇️|flecha abajo|down arrow
↗️|flecha diagonal arriba derecha|up-right arrow
↘️|flecha diagonal abajo derecha|down-right arrow
↙️|flecha diagonal abajo izquierda|down-left arrow
↖️|flecha diagonal arriba izquierda|up-left arrow
↕️|flecha vertical|up-down arrow
↔️|flecha horizontal|left-right arrow
↩️|flecha curva izquierda|left arrow curving right
↪️|flecha curva derecha|right arrow curving left
⤴️|flecha curva arriba|right arrow curving up
⤵️|flecha curva abajo|right arrow curving down
🔀|aleatorio|cruzar shuffle tracks
`
};

export const EMOJI_CATEGORIES = [
  { id: 'recent', label: 'Recientes', icon: '🕘' },
  { id: 'smileys', label: 'Smileys', icon: '😊' },
  { id: 'people', label: 'Personas', icon: '🧑' },
  { id: 'animals', label: 'Animales', icon: '🐾' },
  { id: 'food', label: 'Comida', icon: '🍕' },
  { id: 'travel', label: 'Viajes', icon: '✈️' },
  { id: 'activities', label: 'Actividades', icon: '⚽' },
  { id: 'objects', label: 'Objetos', icon: '💡' },
  { id: 'symbols', label: 'Símbolos', icon: '❤️' }
];

export const EMOJI_LIST = Object.entries(RAW_EMOJIS).flatMap(([category, block]) =>
  block
    .split('\n')
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const [e, n, k = ''] = line.split('|');
      return { e, n: n || e, k, c: category };
    })
    .filter((item) => Boolean(item.e))
);

export function searchEmojis(query, category = 'recent', recent = []) {
  const q = String(query ?? '').trim().toLowerCase();
  if (q) {
    return EMOJI_LIST.filter((item) =>
      item.n.toLowerCase().includes(q) ||
      item.k.toLowerCase().includes(q) ||
      item.e === q
    ).slice(0, 200);
  }
  if (category === 'recent') {
    const seen = new Set();
    const result = [];
    for (const emoji of Array.isArray(recent) ? recent : []) {
      if (seen.has(emoji)) continue;
      seen.add(emoji);
      const found = EMOJI_LIST.find((item) => item.e === emoji);
      result.push(found || { e: emoji, n: 'Emoji reciente', k: '', c: 'recent' });
    }
    return result;
  }
  if (category === 'all') return EMOJI_LIST;
  return EMOJI_LIST.filter((item) => item.c === category);
}

export function pushRecent(list, emoji) {
  const current = Array.isArray(list) ? list.filter((item) => item !== emoji) : [];
  return [emoji, ...current].slice(0, 30);
}

// ---------------------------------------------------------------------------
// Subida de archivos a terceros (FormData)
// ---------------------------------------------------------------------------

function safeErrorText(text) {
  const trimmed = String(text ?? '').trim();
  if (!trimmed) return 'respuesta vacía';
  return trimmed.length > 240 ? `${trimmed.slice(0, 240)}…` : trimmed;
}

async function parseJsonResponse(response) {
  const text = await response.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch (_) {
    json = null;
  }
  return { text, json };
}

function ensureHttpUrl(value, providerLabel) {
  const url = String(value ?? '').trim();
  if (!/^https?:\/\//i.test(url)) {
    throw new Error(`Respuesta inválida de ${providerLabel}: no devolvió una URL HTTP.`);
  }
  return url;
}

export async function uploadFile(file, config = {}) {
  if (!(file instanceof Blob)) {
    throw new Error('No hay archivo para subir.');
  }
  const provider = config.provider || 'litterbox';
  const filename = file.name || `archivo-${Date.now()}`;
  const customUrl = String(config.customUrl ?? '').trim();
  const apiKey = String(config.apiKey ?? '').trim();

  if (provider === 'litterbox') {
    const endpoint = customUrl || 'https://litterbox.catbox.moe/resources/internals/api.php';
    const form = new FormData();
    form.append('reqtype', 'fileupload');
    form.append('time', config.litterboxTime || '72h');
    form.append('fileToUpload', file, filename);
    const response = await fetch(endpoint, { method: 'POST', body: form });
    const text = await response.text();
    if (!response.ok) {
      throw new Error(`Error de Litterbox (${response.status}): ${safeErrorText(text)}`);
    }
    return ensureHttpUrl(text, 'Litterbox');
  }

  if (provider === 'imagekit') {
    if (!apiKey) {
      throw new Error('Configura tu Private Key de ImageKit en Configuración → Archivos.');
    }
    const endpoint = customUrl || 'https://upload.imagekit.io/api/v1/files/upload';
    const form = new FormData();
    form.append('fileName', filename);
    form.append('useUniqueFileName', 'true');
    form.append('file', file, filename);
    let authValue;
    try {
      authValue = btoa(`${apiKey}:`);
    } catch (_) {
      throw new Error('La clave de ImageKit contiene caracteres no válidos.');
    }
    const response = await fetch(endpoint, {
      method: 'POST',
      headers: { Authorization: `Basic ${authValue}` },
      body: form
    });
    const { text, json } = await parseJsonResponse(response);
    if (!response.ok) {
      const detail = json?.message || text || 'error desconocido';
      throw new Error(`Error de ImageKit (${response.status}): ${safeErrorText(detail)}`);
    }
    return ensureHttpUrl(json?.url, 'ImageKit');
  }

  if (provider === 'imgbb') {
    if (!apiKey) {
      throw new Error('Configura tu API Key de ImgBB en Configuración → Archivos.');
    }
    let endpoint = customUrl || 'https://api.imgbb.com/1/upload';
    if (!/[?&]key=/.test(endpoint)) {
      endpoint += `${endpoint.includes('?') ? '&' : '?'}key=${encodeURIComponent(apiKey)}`;
    }
    const form = new FormData();
    form.append('key', apiKey);
    form.append('image', file, filename);
    const response = await fetch(endpoint, { method: 'POST', body: form });
    const { text, json } = await parseJsonResponse(response);
    if (!response.ok || !json?.success) {
      const detail = json?.error?.message || json?.error || text || 'error desconocido';
      throw new Error(`Error de ImgBB (${response.status}): ${safeErrorText(detail)}`);
    }
    return ensureHttpUrl(json?.data?.url, 'ImgBB');
  }

  if (provider === 'custom') {
    if (!customUrl) {
      throw new Error('Configura la URL del servicio de subida en Configuración → Archivos.');
    }
    const form = new FormData();
    form.append('file', file, filename);
    form.append('fileName', filename);
    const headers = {};
    if (apiKey) headers.Authorization = `Bearer ${apiKey}`;
    const response = await fetch(customUrl, { method: 'POST', headers, body: form });
    const { text, json } = await parseJsonResponse(response);
    if (!response.ok) {
      throw new Error(`Error del servicio de subida (${response.status}): ${safeErrorText(text)}`);
    }
    const fromJson =
      json?.url ||
      json?.link ||
      json?.data?.url ||
      json?.data?.link ||
      json?.result?.url;
    if (fromJson) return ensureHttpUrl(fromJson, 'servicio de subida');
    if (/^https?:\/\//i.test(text.trim())) return text.trim();
    throw new Error(`El servicio de subida no devolvió una URL válida: ${safeErrorText(text)}`);
  }

  throw new Error(`Proveedor de subida desconocido: ${provider}`);
}

// ---------------------------------------------------------------------------
// Traducción por IA (endpoint OpenAI-compatible)
// ---------------------------------------------------------------------------

function languageName(code) {
  switch (String(code ?? '').trim().toLowerCase()) {
    case 'en':
    case 'english':
      return 'English';
    case 'es':
    case 'spanish':
    case 'español':
    case 'espanol':
      return 'Spanish';
    default:
      return String(code ?? '').trim();
  }
}

export function normalizeAiEndpoint(url) {
  const trimmed = String(url ?? '').trim().replace(/\/+$/, '');
  if (!trimmed) return '';
  if (/\/chat\/completions$/i.test(trimmed)) return trimmed;
  return `${trimmed}/chat/completions`;
}

/**
 * Traduce texto usando un endpoint compatible con OpenAI.
 * Solo se ejecuta si URL, Model y API Key están completos.
 */
export async function translateText(text, ai, options = {}) {
  if (!aiReady(ai)) {
    throw new Error('La traducción IA no está configurada (URL, Model y API Key son obligatorios).');
  }
  const source = String(text ?? '').trim();
  if (!source) throw new Error('No hay texto para traducir.');

  const endpoint = normalizeAiEndpoint(ai.url);
  const model = String(ai.model ?? '').trim();
  const apiKey = String(ai.apiKey ?? '').trim();
  const auto = Boolean(options.auto);
  const from = languageName(options.from || 'es');
  const to = languageName(options.to || 'en');

  const systemPrompt = auto
    ? 'Detect the language of the user text. If it is Spanish, translate it to English; otherwise translate it to Spanish. Output ONLY the translated text without quotes, explanations, or extra formatting.'
    : `You are a translator. Translate the user text from ${from} to ${to}. Output ONLY the translated text without quotes, explanations, or extra formatting.`;

  const body = {
    model,
    temperature: 0.1,
    messages: [
      { role: 'system', content: systemPrompt },
      { role: 'user', content: source }
    ]
  };

  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 30000);
  let response;
  try {
    response = await fetch(endpoint, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Authorization: `Bearer ${apiKey}`
      },
      body: JSON.stringify(body),
      signal: controller.signal
    });
  } catch (error) {
    clearTimeout(timeout);
    if (error?.name === 'AbortError') {
      throw new Error('Tiempo de espera agotado al contactar el servicio de IA.');
    }
    throw new Error(`No se pudo contactar el servicio de IA: ${error?.message || error}`);
  }
  clearTimeout(timeout);

  const { text: rawText, json } = await parseJsonResponse(response);
  if (!response.ok) {
    const detail = json?.error?.message || json?.message || rawText || 'error desconocido';
    throw new Error(`Error de IA (${response.status}): ${safeErrorText(detail)}`);
  }

  let content = json?.choices?.[0]?.message?.content;
  if (Array.isArray(content)) {
    content = content.map((part) => (typeof part === 'string' ? part : part?.text || '')).join('');
  }
  if (typeof content !== 'string') {
    throw new Error('Respuesta de IA sin contenido utilizable.');
  }
  content = content.trim();
  if (
    (content.startsWith('"') && content.endsWith('"')) ||
    (content.startsWith("'") && content.endsWith("'"))
  ) {
    content = content.slice(1, -1).trim();
  }
  if (!content) throw new Error('La IA devolvió una traducción vacía.');
  return content;
}

// ---------------------------------------------------------------------------
// Notificaciones web opcionales
// ---------------------------------------------------------------------------

export function notificationPermission() {
  if (typeof Notification === 'undefined') return 'unsupported';
  return Notification.permission;
}

export async function requestNotificationPermission() {
  if (typeof Notification === 'undefined') return 'unsupported';
  if (Notification.permission === 'granted' || Notification.permission === 'denied') {
    return Notification.permission;
  }
  try {
    return await Notification.requestPermission();
  } catch (error) {
    console.warn('IRClassic Web: no se pudo solicitar permiso de notificaciones', error);
    return Notification.permission;
  }
}

export function showNotification(title, body, options = {}) {
  if (typeof Notification === 'undefined') return false;
  if (Notification.permission !== 'granted') return false;
  try {
    const notification = new Notification(title, {
      body,
      icon: options.icon || './assets/icon.png',
      badge: options.badge || './assets/icon.png',
      tag: options.tag || 'irclassic',
      renotify: Boolean(options.renotify),
      silent: Boolean(options.silent)
    });
    notification.onclick = () => {
      try {
        window.focus();
      } catch (_) {
        // ignorar
      }
      if (typeof options.onClick === 'function') options.onClick();
      notification.close();
    };
    return true;
  } catch (error) {
    console.warn('IRClassic Web: error mostrando notificación', error);
    return false;
  }
}
